// SPDX-License-Identifier: GPL-3.0-or-later
// Test programs run in a private staging folder containing wing/.
#pragma once
#include "chupito.h"
#include <string>
#ifdef _WIN32
#include <windows.h>
#else
#include <dlfcn.h>
#include <cstdio>
#endif

inline GetChupitoApi test_module(const char *name) {
#ifdef _WIN32
    const std::string path = std::string(".\\wing\\") + name + ".dll";
    const auto module = LoadLibraryA(path.c_str());
    return module ? reinterpret_cast<GetChupitoApi>(GetProcAddress(module, "chupito_access")) : nullptr;
#else
    const std::string path = std::string("./wing/") + name + ".so";
    auto module = dlopen(path.c_str(), RTLD_NOW | RTLD_LOCAL);
    auto get = module ? reinterpret_cast<GetChupitoApi>(dlsym(module, "chupito_access")) : nullptr;
    if (!get) std::fprintf(stderr, "Could not load %s: %s\n", path.c_str(), dlerror());
    return get;
#endif
}
