#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <Windows.h>
#include <vise.h>
#include <cstdio>

static int registered = 0;
static int unregistered = 0;
static void VISE_CALL log_line(void*, vise_log_level_t, vise_str_view_t text) {
    if (text.data) std::printf("%.*s\n", static_cast<int>(text.len), text.data);
}
static vise_status_t VISE_CALL register_tick(void*, vise_tick_fn, void*, vise_handle_t* out) {
    if (!out) return VISE_ERR_INVALID_ARG;
    out->id = 1; ++registered; return VISE_OK;
}
static vise_status_t VISE_CALL unregister_tick(void*, vise_handle_t) {
    ++unregistered; return VISE_OK;
}
int main(int argc, char** argv) {
    if (argc != 2) return 1;
    HMODULE module = LoadLibraryA(argv[1]);
    if (!module) { std::printf("LoadLibrary failed %lu\n", GetLastError()); return 2; }
    auto init = reinterpret_cast<vise_plugin_entry_fn>(GetProcAddress(module, "vise_plugin_init"));
    auto shutdown = reinterpret_cast<vise_plugin_shutdown_fn>(GetProcAddress(module, "vise_plugin_shutdown"));
    if (!init || !shutdown) return 3;
    vise_host_api_v1 host{};
    host.size = sizeof(host); host.abi_major = VISE_ABI_MAJOR;
    host.abi_minor = VISE_ABI_MINOR - 1;
    host.log = &log_line; host.register_tick = &register_tick; host.unregister_tick = &unregister_tick;
    vise_plugin_info_v1 info{}; info.size = sizeof(info);
    if (init(&host, &info) != VISE_ERR_ABI_MISMATCH) return 4;
    host.abi_minor = VISE_ABI_MINOR;
    if (init(&host, &info) != VISE_OK) return 5;
    if (info.abi_minor != VISE_ABI_MINOR || registered != 1) return 6;
    shutdown(&host);
    if (unregistered != 1) return 7;
    FreeLibrary(module);
    std::printf("Compatibility smoke passed: original host ABI 1.%u, clean init/shutdown, older host rejected.\n", VISE_ABI_MINOR);
    return 0;
}
