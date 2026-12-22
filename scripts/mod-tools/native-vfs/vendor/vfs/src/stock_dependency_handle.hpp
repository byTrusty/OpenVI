#pragma once
#include <cstdint>
namespace vise_vfs::stock_dependency {
inline constexpr uint32_t slot_mask = 0x0FFFFFFFu;
[[nodiscard]] constexpr uint32_t resolve(uint32_t observed, uint32_t tagged_slot, uint64_t saved) noexcept {
    const uint32_t slot = tagged_slot & slot_mask;
    const uint32_t source = static_cast<uint32_t>(saved);
    if ((observed >> 16u) != 0u || slot == slot_mask ||
        static_cast<uint32_t>(saved >> 32u) != slot ||
        (source >> 16u) == 0u || (source & 0xFFFFu) == 0xFFFFu) return observed;
    return source;
}
}
