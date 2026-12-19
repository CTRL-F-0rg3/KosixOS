// test-cxx: the C++ runtime of the x86_64-kosix toolchain (libstdc++,
// libgcc unwinder) on KosixOS. Every check prints "ok" or "BŁĄD".

#include <atomic>
#include <chrono>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <map>
#include <memory>
#include <mutex>
#include <stdexcept>
#include <string>
#include <thread>
#include <typeinfo>
#include <vector>

namespace {

int failures = 0;

void check(const char *name, bool ok) {
    std::cout << (ok ? "ok    " : "BŁĄD  ") << name << '\n';
    if (!ok) {
        ++failures;
    }
}

struct Base {
    virtual ~Base() = default;
};

struct Derived : Base {};

int throw_through_frames(int depth) {
    if (depth == 0) {
        throw std::runtime_error("głęboko");
    }
    std::string keep_alive(16, 'x');
    return throw_through_frames(depth - 1) + static_cast<int>(keep_alive.size());
}

bool exceptions() {
    try {
        throw_through_frames(32);
    } catch (const std::runtime_error &e) {
        return std::string(e.what()) == "głęboko";
    }
    return false;
}

bool rtti() {
    std::unique_ptr<Base> b = std::make_unique<Derived>();
    return dynamic_cast<Derived *>(b.get()) != nullptr && typeid(*b) == typeid(Derived);
}

bool threads() {
    std::atomic<int> sum{0};
    std::mutex lock;
    std::map<int, int> seen;
    std::vector<std::thread> pool;
    for (int t = 0; t < 8; ++t) {
        pool.emplace_back([&, t] {
            for (int i = 0; i < 1000; ++i) {
                sum.fetch_add(1);
            }
            std::lock_guard<std::mutex> guard(lock);
            seen[t] = 1;
        });
    }
    for (auto &th : pool) {
        th.join();
    }
    return sum == 8000 && seen.size() == 8;
}

thread_local int per_thread = 1;

bool thread_locals() {
    per_thread = 5;
    int in_other = 0;
    std::thread([&] { in_other = per_thread; }).join();
    return per_thread == 5 && in_other == 1;
}

bool exception_in_thread() {
    std::exception_ptr caught;
    std::thread([&] {
        try {
            throw std::logic_error("wątek");
        } catch (...) {
            caught = std::current_exception();
        }
    }).join();
    try {
        if (caught) {
            std::rethrow_exception(caught);
        }
    } catch (const std::logic_error &) {
        return true;
    }
    return false;
}

bool files() {
    namespace fs = std::filesystem;
    fs::path dir = fs::temp_directory_path() / "test-cxx";
    fs::create_directories(dir);
    {
        std::ofstream out(dir / "plik.txt");
        out << "KosixOS " << 42 << '\n';
    }
    std::ifstream in(dir / "plik.txt");
    std::string word;
    int number = 0;
    in >> word >> number;
    bool ok = word == "KosixOS" && number == 42 && fs::file_size(dir / "plik.txt") == 11;
    fs::remove_all(dir);
    return ok && !fs::exists(dir);
}

bool clocks() {
    auto start = std::chrono::steady_clock::now();
    std::this_thread::sleep_for(std::chrono::milliseconds(20));
    return std::chrono::steady_clock::now() - start >= std::chrono::milliseconds(20);
}

} // namespace

int main() {
    check("wyjątki przez 32 ramki", exceptions());
    check("RTTI: dynamic_cast i typeid", rtti());
    check("std::thread, mutex, atomic", threads());
    check("thread_local", thread_locals());
    check("wyjątek przeniesiony między wątkami", exception_in_thread());
    check("std::filesystem i fstream", files());
    check("std::chrono i sleep_for", clocks());
    std::cout << (failures == 0 ? "wszystko działa\n" : "są błędy\n");
    return failures == 0 ? 0 : 1;
}
