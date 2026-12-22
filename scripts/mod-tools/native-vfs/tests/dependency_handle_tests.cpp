#include "stock_dependency_handle.hpp"
#include <cassert>
#include <cstdio>
int main() {
    constexpr uint32_t raw = 12u, slot = 80599u, stock = 0x065E0040u;
    constexpr uint64_t saved = (uint64_t{slot} << 32u) | stock;
    for (uint32_t flags = 0u; flags < 16u; ++flags) {
        assert(vise_vfs::stock_dependency::resolve(raw, slot | flags << 28u, saved) == stock);
        assert(vise_vfs::stock_dependency::resolve(raw, (slot + 1u) | flags << 28u, saved) == raw);
    }
    assert(vise_vfs::stock_dependency::resolve(stock, slot, saved) == stock);
    assert(vise_vfs::stock_dependency::resolve(raw, 0xFFFFFFFFu, saved) == raw);
    assert(vise_vfs::stock_dependency::resolve(raw, slot, uint64_t{slot} << 32u) == raw);
    assert(vise_vfs::stock_dependency::resolve(raw, slot, (uint64_t{slot} << 32u) | 0x065EFFFFu) == raw);
    std::puts("Dependency lookup: all flag combinations, wrong-slot isolation and invalid-source guards passed.");
}
