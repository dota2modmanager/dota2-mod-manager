// Starts Dota's engine cut off from the Steam that is running, so a test never touches the player's account.
// lab.py builds it and starts it in the game's bin/win64. Local matches only: it wants -insecure.
//
// While the variable is set, Steam's own client library looks for a Steam of another name and finds none.
// A local match still needs an anonymous game server from Steam, so the variable goes once the menu is up
// (event mm_lab_menu, answered by mm_lab_done): by then the game has settled on playing without an account.
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define VAR "steam_master_ipc_name_override"
typedef int (*Main)(HINSTANCE, HINSTANCE, const char *, int, const char *, const char *);

static DWORD WINAPI menu_is_up(void *event) {
    WaitForSingleObject(event, INFINITE);
    _putenv(VAR "=");
    SetEnvironmentVariableA(VAR, NULL);
    SetEvent(OpenEventA(EVENT_MODIFY_STATE, FALSE, "mm_lab_done"));
    return 0;
}

int main(void) {
    char bin[MAX_PATH], *args = GetCommandLineA();
    if (!strstr(args, " -insecure")) return fputs("lab.c: only with -insecure\n", stderr), 2;
    _putenv(VAR "=mm_dota_lab");
    SetEnvironmentVariableA(VAR, "mm_dota_lab");
    CreateEventA(NULL, TRUE, FALSE, "mm_lab_done");
    CreateThread(NULL, 0, menu_is_up, CreateEventA(NULL, TRUE, FALSE, "mm_lab_menu"), 0, NULL);
    GetCurrentDirectoryA(MAX_PATH, bin);
    SetDllDirectoryA(bin);
    HMODULE engine = LoadLibraryA("engine2.dll");
    Main start = engine ? (Main)GetProcAddress(engine, "Source2Main") : NULL;
    if (!start) return fprintf(stderr, "lab.c: engine2.dll: error %lu\n", GetLastError()), 3;
    const char *game = getenv("MM_LAB_GAME"); // the folder of gameinfo.gi: the engine takes it from here, not from -game
    args = *args == '"' ? strchr(args + 1, '"') + 1 : args + strcspn(args, " ");
    return start(GetModuleHandleA(NULL), NULL, args + strspn(args, " "), SW_SHOWNORMAL, bin, game ? game : "dota");
}
