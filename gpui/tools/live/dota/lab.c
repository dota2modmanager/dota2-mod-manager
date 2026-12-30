// Starts Dota's engine cut off from the Steam that is running, so a test never touches the player's account.
// lab.py builds it and starts it in the game's bin/win64. Local matches only: it wants -insecure.
//
// While the variable is set, Steam's own client library looks for a Steam of another name and finds none.
// A local match still needs an anonymous game server from Steam, so the variable goes once the menu is up
// (event mm_lab_menu_<pid>, answered by mm_lab_done_<pid>): by then the game has settled on playing without an account.
// Not a moment earlier: after a first refusal Dota asks again, and signs in to the player's account.
#include <winsock2.h>
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define VAR "steam_master_ipc_name_override"
typedef int (*Main)(HINSTANCE, HINSTANCE, const char *, int, const char *, const char *);

static const char *named(const char *what) { // an event of this process alone
    static char name[2][40];
    char *to = name[*what == 'd'];
    return sprintf(to, "mm_lab_%s_%lu", what, GetCurrentProcessId()), to;
}

// The console's port is a constant, so a second Dota has none: ours takes the one in MM_LAB_PORT.
static int(WSAAPI *real_bind)(SOCKET, const struct sockaddr *, int);
static int WSAAPI own_port(SOCKET s, const struct sockaddr *at, int size) {
    struct sockaddr_in to = *(const struct sockaddr_in *)at;
    const char *port = getenv("MM_LAB_PORT");
    if (port && to.sin_family == AF_INET && to.sin_port == _byteswap_ushort(29000)) to.sin_port = _byteswap_ushort((u_short)atoi(port));
    return real_bind(s, to.sin_family == AF_INET ? (struct sockaddr *)&to : at, size);
}

static void console_port(void) {
    char *dll = (char *)LoadLibraryA("vconcomm.dll");
    if (!dll) return;
    real_bind = (void *)GetProcAddress(LoadLibraryA("ws2_32.dll"), "bind");
    IMAGE_NT_HEADERS64 *nt = (void *)(dll + ((IMAGE_DOS_HEADER *)dll)->e_lfanew);
    IMAGE_IMPORT_DESCRIPTOR *from = (void *)(dll + nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT].VirtualAddress);
    for (; from->Name; from++)
        for (void **f = (void **)(dll + from->FirstThunk); *f; f++)
            if (*f == (void *)real_bind) {
                DWORD was;
                VirtualProtect(f, sizeof *f, PAGE_READWRITE, &was);
                *f = (void *)own_port;
                VirtualProtect(f, sizeof *f, was, &was);
            }
}

static DWORD WINAPI menu_is_up(void *event) {
    WaitForSingleObject(event, INFINITE);
    _putenv(VAR "=");
    SetEnvironmentVariableA(VAR, NULL);
    // the engine starts once per machine; a second one, to join this one's match, is let in from here on
    HANDLE *(*last)(void) = (HANDLE *(*)(void))GetProcAddress(GetModuleHandleA("tier0.dll"), "Plat_GetLastGameInstanceMutex");
    HANDLE *lock = last ? last() : NULL; // a flag, then the mutex; the engine frees them at its end
    if (lock && lock[1]) CloseHandle(lock[1]), lock[1] = NULL;
    SetEvent(OpenEventA(EVENT_MODIFY_STATE, FALSE, named("done")));
    return 0;
}

int main(void) {
    char bin[MAX_PATH], *args = GetCommandLineA();
    if (!strstr(args, " -insecure")) return fputs("lab.c: only with -insecure\n", stderr), 2;
    if (!strstr(args, " -dedicated")) { // a server has no player to sign in: it only ever asks for the anonymous one
        _putenv(VAR "=mm_dota_lab");
        SetEnvironmentVariableA(VAR, "mm_dota_lab");
    }
    CreateEventA(NULL, TRUE, FALSE, named("done"));
    CreateThread(NULL, 0, menu_is_up, CreateEventA(NULL, TRUE, FALSE, named("menu")), 0, NULL);
    GetCurrentDirectoryA(MAX_PATH, bin);
    SetDllDirectoryA(bin);
    HMODULE engine = LoadLibraryA("engine2.dll");
    console_port();
    Main start = engine ? (Main)GetProcAddress(engine, "Source2Main") : NULL;
    if (!start) return fprintf(stderr, "lab.c: engine2.dll: error %lu\n", GetLastError()), 3;
    const char *game = getenv("MM_LAB_GAME"); // the folder of gameinfo.gi: the engine takes it from here, not from -game
    args = *args == '"' ? strchr(args + 1, '"') + 1 : args + strcspn(args, " ");
    return start(GetModuleHandleA(NULL), NULL, args + strspn(args, " "), SW_SHOWNORMAL, bin, game ? game : "dota");
}
