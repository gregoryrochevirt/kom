/*
 * kcom — affiche un popup quand un port COM apparaît ou disparaît (Windows).
 *
 * Fenêtre cachée de niveau supérieur : Windows y diffuse WM_DEVICECHANGE
 * (DBT_DEVTYP_PORT) sans RegisterDeviceNotification. À chaque événement, la
 * liste des ports (classe Ports, SetupAPI, valeur PortName) est relue et
 * comparée à la précédente : un ajout = popup + nom copié dans le
 * presse-papiers (à coller dans PuTTY > Serial line), un retrait = popup.
 *
 * Icône dans la zone de notification : clic = liste des ports présents ;
 * menu clic droit = Ports présents / Lancer au démarrage de Windows / Quitter.
 *
 * À propos : auteurs, version ; mise à jour depuis les releases GitHub d'un dépôt
 * « propriétaire/dépôt » (release la plus récente, fichiers kcom.exe et kcom.exe.sha256
 * attachés, SHA-256 vérifié, remplacement de l'exe en place puis relance). Dépôt :
 * variable d'environnement KCOM_UPDATE_REPO, sinon HKCU\Software\kcom\UpdateRepo, sinon
 * valeur fixée à la construction (build.sh, KCOM_UPDATE_REPO ; vide = mise à jour désactivée).
 *
 * Journal : %LOCALAPPDATA%\kcom\kcom.log (une ligne par branchement/débranchement).
 * Ligne de commande : kcom.exe --list     -> écrit la liste sur stdout et quitte ;
 *                     kcom.exe --version  -> écrit la version ;
 *                     kcom.exe --update   -> met à jour l'exe depuis GitHub sans fenêtre.
 */
#ifndef UNICODE
#define UNICODE
#endif
#ifndef _UNICODE
#define _UNICODE
#endif
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <shellapi.h>
#include <setupapi.h>
#include <devguid.h>
#include <dbt.h>
#include <cfgmgr32.h>
#include <shlobj.h>
#include <stdio.h>
#include <wchar.h>
#include <stdlib.h>
#include <winhttp.h>
#include <bcrypt.h>

#define APP_NAME   L"kcom"
#define RUN_KEY    L"Software\\Microsoft\\Windows\\CurrentVersion\\Run"
#define WM_TRAY    (WM_APP + 1)
#define ID_TIMER   1
#define IDM_LIST   100
#define IDM_AUTO   101
#define IDM_QUIT   102
#define IDM_ABOUT  103
#define IDM_UPDATE 104
#define WM_UPD_READY (WM_APP + 2)   /* le nouvel exe est prêt (kcom.exe.new) : bascule + relance */

#include "version.h"   /* généré par build.sh : version, source de mise à jour */
#define WIDEN2(x) L##x
#define WIDEN(x)  WIDEN2(x)
#define VERSION_W WIDEN(KCOM_VERSION)
#define AUTHORS       L"Gregory Roche et Claude Code"
#define MAX_PORTS  256

typedef struct { wchar_t port[32]; wchar_t name[256]; } Port;

static Port g_ports[MAX_PORTS];
static int  g_count;
static NOTIFYICONDATAW g_nid;
static HWND g_wnd;
static HANDLE g_mtx;
static volatile LONG g_upd_busy;

/* ---------- énumération ---------- */

static int port_num(const wchar_t *p) { return (int)wcstol(p + 3, NULL, 10); }

static int cmp_port(const void *a, const void *b)
{
    return port_num(((const Port *)a)->port) - port_num(((const Port *)b)->port);
}

static int enum_ports(Port *out, int max)
{
    int n = 0;
    HDEVINFO h = SetupDiGetClassDevsW(&GUID_DEVCLASS_PORTS, NULL, NULL, DIGCF_PRESENT);
    if (h == INVALID_HANDLE_VALUE) return 0;
    SP_DEVINFO_DATA d = { .cbSize = sizeof d };
    for (DWORD i = 0; n < max && SetupDiEnumDeviceInfo(h, i, &d); i++) {
        HKEY k = SetupDiOpenDevRegKey(h, &d, DICS_FLAG_GLOBAL, 0, DIREG_DEV, KEY_READ);
        if (k == INVALID_HANDLE_VALUE) continue;
        ULONG st = 0, pb = 0;   /* port désactivé ou en erreur = inutilisable : ignoré */
        if (CM_Get_DevNode_Status(&st, &pb, d.DevInst, 0) != CR_SUCCESS || !(st & DN_STARTED)) {
            RegCloseKey(k); continue;
        }
        wchar_t pn[32] = L"";
        DWORD sz = sizeof pn - sizeof(wchar_t), type = 0;
        LONG r = RegQueryValueExW(k, L"PortName", NULL, &type, (BYTE *)pn, &sz);
        RegCloseKey(k);
        if (r != ERROR_SUCCESS || type != REG_SZ || _wcsnicmp(pn, L"COM", 3) != 0) continue;
        Port *p = &out[n++];
        wcsncpy(p->port, pn, 31); p->port[31] = 0;
        p->name[0] = 0;
        if (!SetupDiGetDeviceRegistryPropertyW(h, &d, SPDRP_FRIENDLYNAME, NULL,
                (BYTE *)p->name, sizeof p->name - sizeof(wchar_t), NULL))
            SetupDiGetDeviceRegistryPropertyW(h, &d, SPDRP_DEVICEDESC, NULL,
                (BYTE *)p->name, sizeof p->name - sizeof(wchar_t), NULL);
        p->name[255] = 0;
    }
    SetupDiDestroyDeviceInfoList(h);
    qsort(out, n, sizeof *out, cmp_port);
    return n;
}

static const Port *find(const Port *a, int n, const wchar_t *port)
{
    for (int i = 0; i < n; i++) if (_wcsicmp(a[i].port, port) == 0) return &a[i];
    return NULL;
}

static void list_text(wchar_t *buf, size_t cap)
{
    buf[0] = 0;
    if (g_count == 0) { wcsncat(buf, L"Aucun port COM présent.", cap - 1); return; }
    for (int i = 0; i < g_count; i++) {
        wchar_t line[320];
        _snwprintf(line, 320, L"%ls\t%ls\n", g_ports[i].port, g_ports[i].name);
        line[319] = 0;
        wcsncat(buf, line, cap - wcslen(buf) - 1);
    }
}

/* ---------- popup, presse-papiers, démarrage auto ---------- */

static DWORD WINAPI popup_thread(LPVOID arg)
{
    wchar_t *msg = arg;
    MessageBoxW(NULL, msg, APP_NAME L" — port série",
                MB_OK | MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND);
    free(msg);
    return 0;
}

/* popup non bloquant : la boucle de messages continue de recevoir les événements */
static void popup(const wchar_t *msg)
{
    wchar_t *copy = _wcsdup(msg);
    if (!copy) return;
    HANDLE t = CreateThread(NULL, 0, popup_thread, copy, 0, NULL);
    if (t) CloseHandle(t); else free(copy);
}

static void clipboard(HWND w, const wchar_t *text)
{
    size_t sz = (wcslen(text) + 1) * sizeof(wchar_t);
    HGLOBAL g = GlobalAlloc(GMEM_MOVEABLE, sz);
    if (!g) return;
    memcpy(GlobalLock(g), text, sz);
    GlobalUnlock(g);
    if (OpenClipboard(w)) {
        EmptyClipboard();
        if (!SetClipboardData(CF_UNICODETEXT, g)) GlobalFree(g);
        CloseClipboard();
    } else GlobalFree(g);
}

static BOOL autostart_get(void)
{
    HKEY k; BOOL on = FALSE;
    if (RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, 0, KEY_READ, &k) == ERROR_SUCCESS) {
        on = RegQueryValueExW(k, APP_NAME, NULL, NULL, NULL, NULL) == ERROR_SUCCESS;
        RegCloseKey(k);
    }
    return on;
}

static void autostart_set(BOOL on)
{
    HKEY k;
    if (RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, 0, KEY_SET_VALUE, &k) != ERROR_SUCCESS) return;
    if (on) {
        wchar_t exe[MAX_PATH], val[MAX_PATH + 2];
        GetModuleFileNameW(NULL, exe, MAX_PATH);
        _snwprintf(val, MAX_PATH + 2, L"\"%ls\"", exe);
        val[MAX_PATH + 1] = 0;
        RegSetValueExW(k, APP_NAME, 0, REG_SZ, (BYTE *)val, (DWORD)((wcslen(val) + 1) * sizeof(wchar_t)));
    } else {
        RegDeleteValueW(k, APP_NAME);
    }
    RegCloseKey(k);
}

/* journal : %LOCALAPPDATA%\\kcom\\kcom.log (UTF-8, une ligne par événement) */
static void log_text(const wchar_t *text)
{
    wchar_t path[MAX_PATH];
    if (FAILED(SHGetFolderPathW(NULL, CSIDL_LOCAL_APPDATA | CSIDL_FLAG_CREATE, NULL, 0, path))) return;
    wcsncat(path, L"\\kcom", MAX_PATH - wcslen(path) - 1);
    CreateDirectoryW(path, NULL);
    wcsncat(path, L"\\kcom.log", MAX_PATH - wcslen(path) - 1);
    FILE *f = _wfopen(path, L"ab");
    if (!f) return;
    SYSTEMTIME t; GetLocalTime(&t);
    wchar_t w[1200]; char u[3600];
    _snwprintf(w, 1200, L"%04u-%02u-%02u %02u:%02u:%02u %ls\r\n", t.wYear, t.wMonth, t.wDay,
               t.wHour, t.wMinute, t.wSecond, text);
    w[1199] = 0;
    size_t wl = wcslen(w);   /* une ligne par entrée : retours à la ligne du message -> espaces */
    for (size_t i = 0; i + 2 < wl; i++) if (w[i] == L'\n' || w[i] == L'\r') w[i] = L' ';
    int n = WideCharToMultiByte(CP_UTF8, 0, w, -1, u, sizeof u, NULL, NULL);
    if (n > 1) fwrite(u, 1, n - 1, f);
    fclose(f);
}

static void log_line(const wchar_t *what, const Port *p)
{
    wchar_t w[400];
    _snwprintf(w, 400, L"%ls %ls %ls", what, p->port, p->name); w[399] = 0;
    log_text(w);
}

/* ---------- détection des changements ---------- */

static void refresh(HWND w)
{
    static Port now[MAX_PORTS];
    int n = enum_ports(now, MAX_PORTS);
    wchar_t msg[4096] = L"", added[32] = L"";
    int nadd = 0;

    for (int i = 0; i < n; i++)
        if (!find(g_ports, g_count, now[i].port)) {
            wchar_t l[320];
            _snwprintf(l, 320, L"Branché : %ls\n%ls\n\n", now[i].port, now[i].name); l[319] = 0;
            wcsncat(msg, l, 4095 - wcslen(msg));
            if (nadd++ == 0) wcscpy(added, now[i].port);
            log_line(L"branche", &now[i]);
        }
    for (int i = 0; i < g_count; i++)
        if (!find(now, n, g_ports[i].port)) {
            wchar_t l[320];
            _snwprintf(l, 320, L"Débranché : %ls\n%ls\n\n", g_ports[i].port, g_ports[i].name); l[319] = 0;
            log_line(L"debranche", &g_ports[i]);
            wcsncat(msg, l, 4095 - wcslen(msg));
        }

    memcpy(g_ports, now, n * sizeof *now);
    g_count = n;

    /* infobulle de l'icône = ports présents */
    wchar_t tip[128] = APP_NAME L" :";
    if (n == 0) wcscat(tip, L" aucun port");
    for (int i = 0; i < n && wcslen(tip) + 8 < 127; i++) { wcscat(tip, L" "); wcscat(tip, now[i].port); }
    wcsncpy(g_nid.szTip, tip, 127);
    g_nid.uFlags = NIF_TIP;
    Shell_NotifyIconW(NIM_MODIFY, &g_nid);

    if (!msg[0]) return;
    if (nadd) {
        clipboard(w, added);
        wchar_t l[160];
        _snwprintf(l, 160, L"« %ls » copié dans le presse-papiers (PuTTY > Serial line).", added); l[159] = 0;
        wcsncat(msg, l, 4095 - wcslen(msg));
    }
    popup(msg);
}

/* ---------- à propos / mise à jour ---------- */

static BOOL repo_ok(const wchar_t *r)
{
    int slash = 0;
    if (!r[0] || r[0] == L'/') return FALSE;
    for (; *r; r++) {
        if (*r == L'/') { if (++slash > 1 || !r[1]) return FALSE; continue; }
        if (!((*r >= L'a' && *r <= L'z') || (*r >= L'A' && *r <= L'Z') || (*r >= L'0' && *r <= L'9')
              || *r == L'-' || *r == L'_' || *r == L'.')) return FALSE;
    }
    return slash == 1;
}

/* dépôt GitHub « propriétaire/dépôt » ; chaîne vide si aucun (ou invalide) */
static void update_repo(wchar_t *out, size_t cap)
{
    DWORD sz = (DWORD)(cap * sizeof(wchar_t));
    DWORD el = GetEnvironmentVariableW(L"KCOM_UPDATE_REPO", out, (DWORD)cap);   /* priorité : variable d'environnement */
    if (el == 0 || el >= cap)
    if (RegGetValueW(HKEY_CURRENT_USER, L"Software\\kcom", L"UpdateRepo", RRF_RT_REG_SZ, NULL, out, &sz) != ERROR_SUCCESS
        || !out[0])
        wcsncpy(out, WIDEN(KCOM_UPDATE_REPO_DEFAULT), cap - 1);
    out[cap - 1] = 0;
    if (!repo_ok(out)) out[0] = 0;
}

/* valeur texte d'une clé JSON ("cle": "valeur"), espaces tolérés ; FALSE si absente */
static BOOL json_str(const char *body, const char *key, char *out, size_t cap)
{
    char pat[64];
    snprintf(pat, sizeof pat, "\"%s\"", key);
    const char *p = body ? strstr(body, pat) : NULL;
    if (!p) return FALSE;
    p += strlen(pat);
    while (*p == ' ' || *p == '\t' || *p == '\r' || *p == '\n') p++;
    if (*p++ != ':') return FALSE;
    while (*p == ' ' || *p == '\t' || *p == '\r' || *p == '\n') p++;
    if (*p++ != '"') return FALSE;
    size_t i = 0;
    while (p[i] && p[i] != '"' && i + 1 < cap) { out[i] = p[i]; i++; }
    out[i] = 0;
    return p[i] == '"';
}

/* GET http(s) -> tampon alloué (terminé par 0). Retourne le code HTTP, 0 si erreur réseau. */
static int http_get(const wchar_t *url, char **body, DWORD *len)
{
    *body = NULL; *len = 0;
    URL_COMPONENTSW u = { .dwStructSize = sizeof u };
    wchar_t host[256], path[2048];
    u.lpszHostName = host; u.dwHostNameLength = 256;
    u.lpszUrlPath = path;  u.dwUrlPathLength = 2048;
    if (!WinHttpCrackUrl(url, 0, 0, &u)) return 0;
    int code = 0;
    HINTERNET s = WinHttpOpen(L"kcom/" VERSION_W, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                              WINHTTP_NO_PROXY_NAME, WINHTTP_NO_PROXY_BYPASS, 0);
    HINTERNET c = s ? WinHttpConnect(s, host, u.nPort, 0) : NULL;
    HINTERNET r = c ? WinHttpOpenRequest(c, L"GET", path, NULL, WINHTTP_NO_REFERER, WINHTTP_DEFAULT_ACCEPT_TYPES,
                                         u.nScheme == INTERNET_SCHEME_HTTPS ? WINHTTP_FLAG_SECURE : 0) : NULL;
    if (r) WinHttpSetTimeouts(r, 5000, 5000, 15000, 60000);
    if (r && WinHttpSendRequest(r, WINHTTP_NO_ADDITIONAL_HEADERS, 0, NULL, 0, 0, 0) && WinHttpReceiveResponse(r, NULL)) {
        DWORD sc = 0, scl = sizeof sc;
        WinHttpQueryHeaders(r, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, NULL, &sc, &scl, NULL);
        DWORD cap = 1 << 16, n = 0, got;
        char *b = malloc(cap + 1);
        while (b && WinHttpQueryDataAvailable(r, &got) && got) {
            if (n + got > 64u << 20) { free(b); b = NULL; break; }        /* 64 Mo maximum */
            if (n + got > cap) { while (n + got > cap) cap *= 2; char *nb = realloc(b, cap + 1); if (!nb) { free(b); b = NULL; break; } b = nb; }
            if (!WinHttpReadData(r, b + n, got, &got)) { free(b); b = NULL; break; }
            n += got;
        }
        if (b) { b[n] = 0; *body = b; *len = n; code = (int)sc; }
    }
    if (r) WinHttpCloseHandle(r);
    if (c) WinHttpCloseHandle(c);
    if (s) WinHttpCloseHandle(s);
    return code;
}

/* "v1.2.3" ou "1.2.3" -> 1002003 ; -1 si illisible */
static long ver_num(const char *v)
{
    int a, b, c;
    if (*v == 'v' || *v == 'V') v++;
    if (sscanf(v, "%d.%d.%d", &a, &b, &c) != 3 || a < 0 || b < 0 || c < 0 || b > 999 || c > 999) return -1;
    return a * 1000000L + b * 1000L + c;
}

static BOOL sha256_hex(const char *data, DWORD len, char out[65])
{
    BCRYPT_ALG_HANDLE alg; BCRYPT_HASH_HANDLE h; UCHAR d[32];
    if (BCryptOpenAlgorithmProvider(&alg, BCRYPT_SHA256_ALGORITHM, NULL, 0) < 0) return FALSE;
    BOOL ok = BCryptCreateHash(alg, &h, NULL, 0, NULL, 0, 0) >= 0
           && BCryptHashData(h, (PUCHAR)data, len, 0) >= 0
           && BCryptFinishHash(h, d, 32, 0) >= 0;
    if (ok) BCryptDestroyHash(h);
    BCryptCloseAlgorithmProvider(alg, 0);
    for (int i = 0; ok && i < 32; i++) sprintf(out + 2 * i, "%02x", d[i]);
    return ok;
}

static void exe_path(wchar_t *p, const wchar_t *suffix)
{
    GetModuleFileNameW(NULL, p, MAX_PATH - 8);
    wcscat(p, suffix);
}

/* mode ligne de commande (--update) : messages sur stdout, réponse « oui » automatique */
static BOOL g_cli;
static volatile LONG g_cli_ready;

static int ask(const wchar_t *msg, UINT type)
{
    {
        wchar_t l[1100];
        _snwprintf(l, 1100, L"mise-a-jour %ls", msg); l[1099] = 0;
        log_text(l);
    }
    if (!g_cli) return MessageBoxW(NULL, msg, APP_NAME L" — mise à jour", type | MB_TOPMOST);
    char u[4096]; DWORD wr;
    int n = WideCharToMultiByte(CP_UTF8, 0, msg, -1, u, sizeof u - 1, NULL, NULL);
    HANDLE so = GetStdHandle(STD_OUTPUT_HANDLE);
    if (n > 1 && so && so != INVALID_HANDLE_VALUE) { u[n - 1] = '\n'; WriteFile(so, u, n, &wr, NULL); }
    return IDYES;
}

/* thread : interroge GitHub ; interactive = afficher aussi « à jour » et les erreurs */
static DWORD WINAPI update_thread(LPVOID arg)
{
    BOOL interactive = (BOOL)(INT_PTR)arg;
    wchar_t base[512], url[1024], msg[1024];
    char *body = NULL; DWORD len = 0;
    update_repo(base, 512);
    if (!base[0]) {
        if (interactive) ask(L"Aucune source de mise à jour configurée.", MB_OK | MB_ICONINFORMATION);
        goto done;
    }

    _snwprintf(url, 1024, L"https://api.github.com/repos/%ls/releases/latest", base); url[1023] = 0;
    int code = http_get(url, &body, &len);
    char tag[64] = "";
    if (!json_str(body, "tag_name", tag, sizeof tag)) tag[0] = 0;
    for (const char *c = tag; *c; c++)   /* le tag entre dans une URL : lettres, chiffres, '.', '-' seulement */
        if (!((*c >= '0' && *c <= '9') || (*c >= 'a' && *c <= 'z') || (*c >= 'A' && *c <= 'Z') || *c == '.' || *c == '-')) { tag[0] = 0; break; }
    free(body);
    long remote = ver_num(tag), local = ver_num(KCOM_VERSION);
    if (code != 200 || remote < 0) {
        if (!interactive) {
            _snwprintf(msg, 1024, L"mise-a-jour verification impossible (HTTP %d) %ls", code, url); msg[1023] = 0;
            log_text(msg);
        }
        if (interactive) {
            _snwprintf(msg, 1024, L"Impossible de lire la dernière version sur GitHub.\n%ls\n(HTTP %d)", url, code); msg[1023] = 0;
            ask(msg, MB_OK | MB_ICONWARNING);
        }
        goto done;
    }
    const char *ver = tag[0] == 'v' || tag[0] == 'V' ? tag + 1 : tag;
    if (remote <= local) {
        if (interactive) {
            _snwprintf(msg, 1024, L"kcom est à jour (version %hs).", KCOM_VERSION); msg[1023] = 0;
            ask(msg, MB_OK | MB_ICONINFORMATION);
        }
        goto done;
    }
    _snwprintf(msg, 1024, L"Version %hs disponible (installée : %hs).\n\nTélécharger et installer maintenant ?\nkcom redémarrera tout seul.",
               ver, KCOM_VERSION); msg[1023] = 0;
    if (ask(msg, MB_YESNO | MB_ICONQUESTION) != IDYES) goto done;

    /* exe + empreinte depuis le registre de paquets générique du projet */
    char *exe = NULL, *sum = NULL; DWORD exe_len = 0, sum_len = 0;
    _snwprintf(url, 1024, L"https://github.com/%ls/releases/download/%hs/kcom.exe.sha256", base, tag); url[1023] = 0;
    int c1 = http_get(url, &sum, &sum_len);
    _snwprintf(url, 1024, L"https://github.com/%ls/releases/download/%hs/kcom.exe", base, tag); url[1023] = 0;
    int c2 = http_get(url, &exe, &exe_len);
    char hex[65] = "";
    BOOL ok = c1 == 200 && c2 == 200 && sum_len >= 64 && exe_len > 1024
           && exe[0] == 'M' && exe[1] == 'Z' && sha256_hex(exe, exe_len, hex) && _strnicmp(hex, sum, 64) == 0;
    if (!ok) {
        _snwprintf(msg, 1024, L"Téléchargement de la version %hs refusé (HTTP %d / %d, empreinte SHA-256 %ls).",
                   ver, c1, c2, (c1 == 200 && c2 == 200) ? L"différente" : L"non vérifiée"); msg[1023] = 0;
        ask(msg, MB_OK | MB_ICONERROR);
        free(exe); free(sum);
        goto done;
    }
    wchar_t np[MAX_PATH];
    exe_path(np, L".new");
    HANDLE f = CreateFileW(np, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    DWORD wr = 0;
    BOOL w_ok = f != INVALID_HANDLE_VALUE && WriteFile(f, exe, exe_len, &wr, NULL) && wr == exe_len;
    if (f != INVALID_HANDLE_VALUE) CloseHandle(f);
    free(exe); free(sum);
    if (!w_ok) {
        DeleteFileW(np);
        _snwprintf(msg, 1024, L"Écriture impossible : %ls\n(erreur %lu ; dossier protégé ? placer kcom.exe dans un dossier de l'utilisateur)",
                   np, GetLastError()); msg[1023] = 0;
        ask(msg, MB_OK | MB_ICONERROR);
        goto done;
    }
    if (g_cli) InterlockedExchange(&g_cli_ready, 1);
    else PostMessageW(g_wnd, WM_UPD_READY, 0, 0);
    return 0;   /* g_upd_busy reste levé : l'application va se relancer */
done:
    InterlockedExchange(&g_upd_busy, 0);
    return 0;
}

static void update_check(BOOL interactive)
{
    if (InterlockedCompareExchange(&g_upd_busy, 1, 0)) return;
    HANDLE t = CreateThread(NULL, 0, update_thread, (LPVOID)(INT_PTR)interactive, 0, NULL);
    if (t) CloseHandle(t); else InterlockedExchange(&g_upd_busy, 0);
}

/* bascule : kcom.exe -> kcom.exe.old, kcom.exe.new -> kcom.exe, relance avec --updated */
static BOOL update_swap(HANDLE mtx)
{
    wchar_t cur[MAX_PATH], old[MAX_PATH], nw[MAX_PATH], cmd[MAX_PATH + 16];
    exe_path(cur, L""); exe_path(old, L".old"); exe_path(nw, L".new");
    DeleteFileW(old);
    if (!MoveFileExW(cur, old, MOVEFILE_REPLACE_EXISTING)) return FALSE;
    if (!MoveFileExW(nw, cur, MOVEFILE_REPLACE_EXISTING)) { MoveFileExW(old, cur, 0); return FALSE; }
    ReleaseMutex(mtx);
    _snwprintf(cmd, MAX_PATH + 16, L"\"%ls\" --updated", cur); cmd[MAX_PATH + 15] = 0;
    STARTUPINFOW si = { .cb = sizeof si }; PROCESS_INFORMATION pi;
    if (!CreateProcessW(cur, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
        MoveFileExW(cur, nw, MOVEFILE_REPLACE_EXISTING); MoveFileExW(old, cur, 0);
        WaitForSingleObject(mtx, 0);
        return FALSE;
    }
    CloseHandle(pi.hThread); CloseHandle(pi.hProcess);
    return TRUE;
}

static DWORD WINAPI about_thread(LPVOID arg)
{
    (void)arg;
    wchar_t msg[1024], src[400] = L"";
    wchar_t repo[256];
    update_repo(repo, 256);
    if (repo[0]) { _snwprintf(src, 400, L"Source : https://github.com/%ls\n", repo); src[399] = 0; }
    _snwprintf(msg, 1024,
        L"kcom — version %hs\n\n"
        L"Affiche le port COM d'un câble série / USB-série branché\n"
        L"et le copie dans le presse-papiers (PuTTY > Serial line).\n\n"
        L"Auteurs : %ls\n"
        L"%ls\n"
        L"Rechercher une mise à jour ?",
        KCOM_VERSION, AUTHORS, src);
    msg[1023] = 0;
    if (MessageBoxW(NULL, msg, L"À propos de kcom", MB_YESNO | MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND) == IDYES)
        update_check(TRUE);
    return 0;
}

static void show_about(void)
{
    HANDLE t = CreateThread(NULL, 0, about_thread, NULL, 0, NULL);
    if (t) CloseHandle(t);
}

/* ---------- fenêtre / icône ---------- */

static void show_menu(HWND w)
{
    HMENU m = CreatePopupMenu();
    AppendMenuW(m, MF_STRING, IDM_LIST, L"Ports présents");
    AppendMenuW(m, MF_STRING | (autostart_get() ? MF_CHECKED : 0), IDM_AUTO, L"Lancer au démarrage de Windows");
    AppendMenuW(m, MF_SEPARATOR, 0, NULL);
    AppendMenuW(m, MF_STRING, IDM_UPDATE, L"Rechercher une mise à jour");
    AppendMenuW(m, MF_STRING, IDM_ABOUT, L"À propos de kcom");
    AppendMenuW(m, MF_SEPARATOR, 0, NULL);
    AppendMenuW(m, MF_STRING, IDM_QUIT, L"Quitter");
    POINT pt; GetCursorPos(&pt);
    SetForegroundWindow(w);
    TrackPopupMenu(m, TPM_RIGHTBUTTON, pt.x, pt.y, 0, w, NULL);
    PostMessageW(w, WM_NULL, 0, 0);
    DestroyMenu(m);
}

static void show_list(void)
{
    wchar_t buf[8192];
    list_text(buf, 8192);
    popup(buf);
}

static LRESULT CALLBACK wndproc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    static UINT taskbar_created;
    switch (msg) {
    case WM_CREATE:
        taskbar_created = RegisterWindowMessageW(L"TaskbarCreated");
        return 0;
    case WM_DEVICECHANGE:
        /* l'énumération peut précéder la fin d'installation du pilote : on relit après 500 ms */
        if (wp == DBT_DEVICEARRIVAL || wp == DBT_DEVICEREMOVECOMPLETE || wp == DBT_DEVNODES_CHANGED)
            SetTimer(w, ID_TIMER, 500, NULL);
        return TRUE;
    case WM_TIMER:
        KillTimer(w, ID_TIMER);
        refresh(w);
        return 0;
    case WM_TRAY:
        if (LOWORD(lp) == WM_LBUTTONUP) show_list();
        else if (LOWORD(lp) == WM_RBUTTONUP || LOWORD(lp) == WM_CONTEXTMENU) show_menu(w);
        return 0;
    case WM_COMMAND:
        switch (LOWORD(wp)) {
        case IDM_LIST: show_list(); break;
        case IDM_AUTO: autostart_set(!autostart_get()); break;
        case IDM_UPDATE: update_check(TRUE); break;
        case IDM_ABOUT: show_about(); break;
        case IDM_QUIT: DestroyWindow(w); break;
        }
        return 0;
    case WM_UPD_READY:
        Shell_NotifyIconW(NIM_DELETE, &g_nid);
        if (update_swap(g_mtx)) { DestroyWindow(w); return 0; }
        Shell_NotifyIconW(NIM_ADD, &g_nid);
        InterlockedExchange(&g_upd_busy, 0);
        popup(L"Mise à jour : remplacement de kcom.exe impossible, version actuelle conservée.");
        return 0;
    case WM_DESTROY:
        Shell_NotifyIconW(NIM_DELETE, &g_nid);
        PostQuitMessage(0);
        return 0;
    }
    if (msg == taskbar_created && taskbar_created) {   /* explorer redémarré */
        g_nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        Shell_NotifyIconW(NIM_ADD, &g_nid);
        return 0;
    }
    return DefWindowProcW(w, msg, wp, lp);
}

static int cli_list(void)
{
    g_count = enum_ports(g_ports, MAX_PORTS);
    wchar_t buf[8192];
    list_text(buf, 8192);
    char out[16384];
    int len = WideCharToMultiByte(CP_UTF8, 0, buf, -1, out, sizeof out, NULL, NULL);
    DWORD wr;
    HANDLE so = GetStdHandle(STD_OUTPUT_HANDLE);
    if (so && so != INVALID_HANDLE_VALUE && len > 1) WriteFile(so, out, len - 1, &wr, NULL);
    return 0;
}

int WINAPI wWinMain(HINSTANCE inst, HINSTANCE prev, PWSTR cmd, int show)
{
    (void)prev; (void)show;
    if (cmd && wcsstr(cmd, L"--list")) return cli_list();
    if (cmd && wcsstr(cmd, L"--version")) {
        DWORD wr; HANDLE so = GetStdHandle(STD_OUTPUT_HANDLE);
        if (so && so != INVALID_HANDLE_VALUE) WriteFile(so, "kcom " KCOM_VERSION "\n", sizeof("kcom " KCOM_VERSION "\n") - 1, &wr, NULL);
        return 0;
    }
    if (cmd && wcsstr(cmd, L"--update") && !wcsstr(cmd, L"--updated")) {
        /* mise à jour sans fenêtre (scripts) : remplace l'exe, sans relancer */
        g_cli = TRUE;
        g_upd_busy = 1;
        update_thread((LPVOID)(INT_PTR)TRUE);
        if (!g_cli_ready) return 1;
        wchar_t cur[MAX_PATH], old[MAX_PATH], nw[MAX_PATH];
        exe_path(cur, L""); exe_path(old, L".old"); exe_path(nw, L".new");
        DeleteFileW(old);
        if (!MoveFileExW(cur, old, MOVEFILE_REPLACE_EXISTING)) { ask(L"Remplacement impossible (renommage de l'exe).", MB_OK); return 2; }
        if (!MoveFileExW(nw, cur, MOVEFILE_REPLACE_EXISTING)) { MoveFileExW(old, cur, 0); ask(L"Remplacement impossible (nouvel exe).", MB_OK); return 2; }
        ask(L"Mise à jour installée (l'ancien exe sera supprimé au prochain lancement).", MB_OK);
        return 0;
    }
    BOOL updated = cmd && wcsstr(cmd, L"--updated");

    /* relance après mise à jour : l'ancienne instance libère le mutex juste après */
    HANDLE mtx = g_mtx = CreateMutexW(NULL, FALSE, L"Local\\kcom-single-instance");
    DWORD wres = mtx ? WaitForSingleObject(mtx, updated ? 15000 : 0) : WAIT_FAILED;
    if (wres != WAIT_OBJECT_0 && wres != WAIT_ABANDONED) {
        MessageBoxW(NULL, L"kcom tourne déjà (icône dans la zone de notification).",
                    APP_NAME, MB_OK | MB_ICONINFORMATION);
        return 0;
    }

    WNDCLASSW wc = { .lpfnWndProc = wndproc, .hInstance = inst, .lpszClassName = L"kcom_wnd" };
    RegisterClassW(&wc);
    /* fenêtre de niveau supérieur jamais affichée (pas HWND_MESSAGE : elle ne recevrait pas les diffusions) */
    HWND w = CreateWindowExW(0, wc.lpszClassName, APP_NAME, WS_OVERLAPPED, 0, 0, 0, 0, NULL, NULL, inst, NULL);
    if (!w) return 1;
    g_wnd = w;
    {   /* ancien exe laissé par une mise à jour */
        wchar_t old[MAX_PATH]; exe_path(old, L".old"); DeleteFileW(old);
    }

    /* en plus des diffusions DBT_DEVTYP_PORT : notifications de toutes les interfaces
       de périphériques (adaptateurs USB-série qui ne diffusent pas, sessions non interactives) */
    DEV_BROADCAST_DEVICEINTERFACE_W f = { .dbcc_size = sizeof f, .dbcc_devicetype = DBT_DEVTYP_DEVICEINTERFACE };
    HDEVNOTIFY hn = RegisterDeviceNotificationW(w, &f, DEVICE_NOTIFY_WINDOW_HANDLE | DEVICE_NOTIFY_ALL_INTERFACE_CLASSES);

    g_nid.cbSize = sizeof g_nid;
    g_nid.hWnd = w;
    g_nid.uID = 1;
    g_nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    g_nid.uCallbackMessage = WM_TRAY;
    g_nid.hIcon = LoadIconW(inst, MAKEINTRESOURCEW(1));
    if (!g_nid.hIcon) g_nid.hIcon = LoadIconW(NULL, IDI_INFORMATION);
    wcscpy(g_nid.szTip, APP_NAME);
    Shell_NotifyIconW(NIM_ADD, &g_nid);

    g_count = enum_ports(g_ports, MAX_PORTS);  /* état initial : pas de popup */
    refresh(w);
    if (updated) {
        wchar_t m2[128];
        _snwprintf(m2, 128, L"kcom mis à jour : version %hs.", KCOM_VERSION); m2[127] = 0;
        popup(m2);
    } else {
        update_check(FALSE);   /* vérification silencieuse au démarrage : ne parle que si une version existe */
    }

    MSG m;
    while (GetMessageW(&m, NULL, 0, 0) > 0) { TranslateMessage(&m); DispatchMessageW(&m); }
    if (hn) UnregisterDeviceNotification(hn);
    ReleaseMutex(mtx);
    return 0;
}
