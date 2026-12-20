#!/usr/bin/env python3
"""Testy wydajności: ten sam algorytm w C, Rust, Zig, Pythonie i xore.

    python3 bench/run.py                 # wszystkie testy, wyniki w bench/RESULTS.md
    python3 bench/run.py fib matmul      # wybrane testy
    python3 bench/run.py --runs 10       # więcej powtórzeń
    python3 bench/run.py --no-python     # bez Pythona (jest bardzo wolny)

Dla każdego języka: kompilacja (czas, rozmiar programu), potem kilka uruchomień.
Podajemy medianę czasu, najlepszy czas i szczytowe zużycie pamięci (RSS).
Wyniki wszystkich języków muszą się zgadzać z wynikiem C — inaczej test jest oznaczony jako błędny.
"""

import os
import platform
import re
import shutil
import statistics
import subprocess
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path

BENCH_DIR = Path(__file__).resolve().parent
REPOSITORY = BENCH_DIR.parent
OUT_DIR = BENCH_DIR / "out"
XORE = REPOSITORY / "target" / "release" / "xore"

BENCHMARKS = {
    "fib": "rekurencja: fib(38), ~126 mln wywołań",
    "sieve": "sito Eratostenesa do 2 mln, 50 razy (duża tablica)",
    "mandelbrot": "zbiór Mandelbrota 1200x800, do 500 iteracji (f64)",
    "collatz": "najdłuższy ciąg Collatza dla liczb < 3 mln (u64, / i %)",
    "matmul": "mnożenie macierzy 200x200, 100 razy (tablice 2D, f64)",
}

# Program, który zbyt długo działa, przerywamy (dotyczy praktycznie tylko Pythona).
TIMEOUT_SECONDS = 300


@dataclass
class Language:
    name: str
    extension: str
    # Polecenie kompilacji: {src}, {out}, {work} są podmieniane. None — język interpretowany.
    compile: list | None
    run: list = field(default_factory=lambda: ["{out}"])
    source_name: str | None = None  # gdy plik nazywa się inaczej niż test (xore: main.xore)
    slow: bool = False  # uruchamiamy raz zamiast --runs razy


LANGUAGES = [
    Language("C (gcc)", "c", ["gcc", "-O2", "-march=native", "{src}", "-o", "{out}"]),
    Language("C (clang)", "c", ["clang", "-O2", "-march=native", "{src}", "-o", "{out}"]),
    Language("Rust", "rs", ["rustc", "-C", "opt-level=3", "-C", "target-cpu=native", "{src}", "-o", "{out}"]),
    Language(
        "Zig (Fast)",
        "zig",
        ["zig", "build-exe", "-O", "ReleaseFast", "{src}", "-femit-bin={out}",
         "--cache-dir", "{work}/zig-cache"],
    ),
    Language(
        "Zig (Safe)",
        "zig",
        ["zig", "build-exe", "-O", "ReleaseSafe", "{src}", "-femit-bin={out}",
         "--cache-dir", "{work}/zig-cache"],
    ),
    Language("xore", "xore", [str(XORE), "build", "{src}", "-o", "{out}", "--out-dir", "{work}"], source_name="main.xore"),
    Language("Python", "py", None, run=[sys.executable, "{src}"], slow=True),
]

REFERENCE = "C (gcc)"


@dataclass
class Result:
    compile_time: float | None = None
    size: int | None = None
    times: list = field(default_factory=list)
    memory_kb: int | None = None
    output: str = ""
    error: str | None = None
    correct: bool | None = None


def substitute(command, **values):
    return [part.format(**values) for part in command]


def run_measured(command, timeout):
    """Uruchamia program; zwraca (czas, wyjście, szczytowy RSS w kB, kod wyjścia)."""
    started = time.perf_counter()
    process = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    try:
        output, _ = process.communicate(timeout=timeout)
    except subprocess.TimeoutExpired:
        process.kill()
        process.communicate()
        raise
    elapsed = time.perf_counter() - started
    return elapsed, output.decode(errors="replace"), process.returncode


MEASURE = OUT_DIR / "measure"


def peak_memory_kb(command, timeout):
    """Szczytowe zużycie pamięci jednego uruchomienia (przez pomocnika `measure.c`)."""
    completed = subprocess.run([str(MEASURE)] + command, capture_output=True, text=True, timeout=timeout)
    match = re.search(r"maxrss=(\d+)", completed.stderr)
    return int(match.group(1)) if match else None


def stripped_size(path):
    """Rozmiar programu bez symboli i informacji dla debuggera (porównywalny między językami)."""
    copy = path.with_name(path.name + ".stripped")
    shutil.copy(path, copy)
    subprocess.run(["strip", str(copy)], capture_output=True)
    return copy.stat().st_size


def numbers(text):
    return [float(match) for match in re.findall(r"-?\d+(?:\.\d+)?", text)]


def same_numbers(left, right):
    a, b = numbers(left), numbers(right)
    return len(a) == len(b) and all(abs(x - y) <= 1e-9 * max(1.0, abs(x), abs(y)) for x, y in zip(a, b))


def run_benchmark(name, languages, runs):
    print(f"\n== {name}: {BENCHMARKS[name]}")
    results = {}
    work = OUT_DIR / name
    work.mkdir(parents=True, exist_ok=True)

    for language in languages:
        result = Result()
        results[language.name] = result
        source = BENCH_DIR / name / (language.source_name or f"{name}.{language.extension}")
        slug = re.sub(r"[^a-z0-9]+", "-", language.name.lower()).strip("-")
        out = work / slug
        values = {"src": str(source), "out": str(out), "work": str(work)}

        if language.compile:
            started = time.perf_counter()
            compiled = subprocess.run(substitute(language.compile, **values), capture_output=True, text=True)
            result.compile_time = time.perf_counter() - started
            if compiled.returncode != 0:
                result.error = "compile error"
                print(f"   {language.name:<12} COMPILE ERROR\n{compiled.stderr or compiled.stdout}")
                continue
            result.size = stripped_size(out)

        command = substitute(language.run, **values)
        count = 1 if language.slow else runs
        try:
            if not language.slow:
                run_measured(command, TIMEOUT_SECONDS)  # rozgrzewka (pamięć podręczna, pliki)
            for _ in range(count):
                elapsed, output, code = run_measured(command, TIMEOUT_SECONDS)
                if code != 0:
                    result.error = f"exit code {code}"
                result.times.append(elapsed)
                result.output = output
            result.memory_kb = peak_memory_kb(command, TIMEOUT_SECONDS)
        except subprocess.TimeoutExpired:
            result.error = f"timeout > {TIMEOUT_SECONDS} s"

        median = f"{statistics.median(result.times):8.3f} s" if result.times else "       -  "
        print(f"   {language.name:<12} {median}   {result.error or ''}")

    reference = results.get(REFERENCE)
    for result in results.values():
        if reference and reference.output and result.output and not result.error:
            result.correct = same_numbers(reference.output, result.output)
    return results


# ---------- raport ----------

def tool_versions():
    def first_line(command):
        try:
            text = subprocess.run(command, capture_output=True, text=True).stdout or ""
            return text.strip().splitlines()[0]
        except (OSError, IndexError):
            return "?"

    return [
        ("gcc", first_line(["gcc", "--version"])),
        ("clang", first_line(["clang", "--version"])),
        ("rustc", first_line(["rustc", "--version"])),
        ("zig", first_line(["zig", "version"])),
        ("python", platform.python_version()),
        ("xore", first_line([str(XORE), "--help"])),
    ]


def cpu_name():
    try:
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.startswith("model name"):
                return line.split(":", 1)[1].strip()
    except OSError:
        pass
    return platform.processor() or "?"


def table(header, rows):
    lines = ["| " + " | ".join(header) + " |", "|" + "|".join("---:" if i else "---" for i in range(len(header))) + "|"]
    lines += ["| " + " | ".join(row) + " |" for row in rows]
    return "\n".join(lines)


def report(all_results, languages, runs):
    names = [language.name for language in languages]
    time_rows, compile_rows, size_rows, memory_rows = [], [], [], []

    for benchmark, results in all_results.items():
        reference = results.get(REFERENCE)
        reference_time = statistics.median(reference.times) if reference and reference.times else None
        time_row, compile_row, size_row, memory_row = [benchmark], [benchmark], [benchmark], [benchmark]
        for name in names:
            result = results[name]
            if result.error:
                time_row.append(result.error)
            elif result.times:
                median = statistics.median(result.times)
                cell = f"{median:.3f} s"
                if reference_time:
                    cell += f" ({median / reference_time:.2f}×)"
                if result.correct is False:
                    cell += " ⚠ wrong result"
                time_row.append(cell)
            else:
                time_row.append("-")
            compile_row.append(f"{result.compile_time:.2f} s" if result.compile_time is not None else "-")
            size_row.append(f"{result.size / 1024:.0f} KiB" if result.size else "-")
            memory_row.append(f"{result.memory_kb / 1024:.1f} MiB" if result.memory_kb else "-")
        time_rows.append(time_row)
        compile_rows.append(compile_row)
        size_rows.append(size_row)
        memory_rows.append(memory_row)

    header = ["test"] + names
    versions = "\n".join(f"- {tool}: `{version}`" for tool, version in tool_versions())
    descriptions = "\n".join(f"- **{name}** — {text}" for name, text in BENCHMARKS.items() if name in all_results)
    return f"""# Testy wydajności xore

Maszyna: {cpu_name()}, {platform.system()} {platform.release()}

Ustawienia: C `-O2 -march=native`, Rust `-C opt-level=3 -C target-cpu=native`,
Zig `ReleaseFast` (bez sprawdzeń) i `ReleaseSafe` (ze sprawdzeniami), xore domyślnie (`-O2`, procesor
maszyny, sprawdzanie indeksów i dzielenia przez zero włączone). Python — CPython, uruchamiany raz.
Pozostałe: mediana z {runs} uruchomień po jednym rozgrzewkowym. W nawiasie: czas względem `{REFERENCE}`.
Czas kompilacji Ziga nie obejmuje jednorazowego budowania jego biblioteki (jest w globalnym cache).

{descriptions}

## Czas działania (mniej = lepiej)

{table(header, time_rows)}

## Szczytowe zużycie pamięci (RSS)

{table(header, memory_rows)}

## Czas kompilacji

{table(header, compile_rows)}

## Rozmiar programu (po `strip`)

{table(header, size_rows)}

## Narzędzia

{versions}
"""


def main():
    args = sys.argv[1:]
    runs = 5
    if "--runs" in args:
        index = args.index("--runs")
        runs = int(args[index + 1])
        del args[index:index + 2]
    languages = LANGUAGES
    if "--no-python" in args:
        args.remove("--no-python")
        languages = [language for language in LANGUAGES if language.name != "Python"]
    selected = args or list(BENCHMARKS)
    unknown = [name for name in selected if name not in BENCHMARKS]
    if unknown:
        sys.exit(f"unknown benchmark(s): {', '.join(unknown)}; available: {', '.join(BENCHMARKS)}")

    print("building the xore compiler (release)...")
    subprocess.run(["cargo", "build", "--release", "-q", "-p", "xore"], cwd=REPOSITORY, check=True)
    shutil.rmtree(OUT_DIR, ignore_errors=True)
    OUT_DIR.mkdir(parents=True)
    subprocess.run(["cc", "-O2", str(BENCH_DIR / "measure.c"), "-o", str(MEASURE)], check=True)

    all_results = {name: run_benchmark(name, languages, runs) for name in selected}
    text = report(all_results, languages, runs)
    (BENCH_DIR / "RESULTS.md").write_text(text)
    print("\n" + text)


if __name__ == "__main__":
    main()
