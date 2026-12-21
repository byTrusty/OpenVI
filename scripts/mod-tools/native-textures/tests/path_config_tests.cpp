#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include "openvi_paths.hpp"
#include <fstream>
#include <iostream>

int main(int argc, char** argv) {
    if (argc != 2) return 1;
    namespace fs = std::filesystem;
    const fs::path root = fs::absolute(argv[1]) / std::to_string(GetCurrentProcessId());
    const auto plugins = root / "runner" / "custom_plugins";
    const auto runner = root / "runner";
    const auto game = root / "separate game";
    fs::create_directories(plugins); fs::create_directories(game / "data" / "ttdb");
    try {
        const auto empty = openvi_textures::read_paths(plugins, runner);
        if (empty.runner != runner || !empty.game.empty()) return 2;
        const auto config = plugins / "openvi-textures.ini";
        const std::wstring text = L"\ufeff[textures]\r\nrunner_dir=" + runner.wstring() + L"\r\ngame_dir=" + game.wstring() + L"\r\n";
        { std::ofstream out(config, std::ios::binary); out.write(reinterpret_cast<const char*>(text.data()), static_cast<std::streamsize>(text.size() * sizeof(wchar_t))); }
        const auto read = openvi_textures::read_paths(plugins, {});
        if (read.runner != runner || read.game != game) return 3;
        fs::remove_all(game);
        bool rejected = false;
        try { (void)openvi_textures::read_paths(plugins, runner); } catch (const std::runtime_error&) { rejected = true; }
        if (!rejected) return 4;
        fs::remove_all(root);
        std::cout << "OpenVI texture path configuration tests passed\n";
        return 0;
    } catch (const std::exception& error) { std::cerr << error.what(); return 5; }
}
