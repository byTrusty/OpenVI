#pragma once
#include <Windows.h>
#include <filesystem>
#include <stdexcept>
#include <string>

namespace openvi_textures {
struct Paths { std::filesystem::path runner; std::filesystem::path game; };
inline Paths read_paths(const std::filesystem::path& plugin_dir, const std::filesystem::path& fallback) {
    const auto file = plugin_dir / L"openvi-textures.ini";
    if (!std::filesystem::exists(file)) return {fallback, {}};
    auto read = [&](const wchar_t* key) {
        wchar_t value[32768]{};
        const auto count = GetPrivateProfileStringW(L"textures", key, L"", value, 32768, file.c_str());
        if (count == 0 || count >= 32767) throw std::runtime_error("OpenVI texture path configuration is incomplete");
        return std::filesystem::path(value);
    };
    Paths result{read(L"runner_dir"), read(L"game_dir")};
    if (!result.runner.is_absolute() || !result.game.is_absolute() ||
        !std::filesystem::is_directory(result.runner) ||
        !std::filesystem::is_directory(result.game / L"data" / L"ttdb"))
        throw std::runtime_error("OpenVI texture paths do not identify an existing runner and game texture directory");
    return result;
}
}
