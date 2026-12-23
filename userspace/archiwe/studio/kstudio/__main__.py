import argparse
import sys
from pathlib import Path

from .generate import BuildError, Project, compile_project, install


def main():
    p = argparse.ArgumentParser(prog="kstudio", description="KosixOS Studio — projektowanie środowisk graficznych")
    p.add_argument("project", nargs="?", help="katalog projektu (desktop.html, style.css, logic.py)")
    p.add_argument("--check", action="store_true", help="tylko sprawdź projekt")
    p.add_argument("--generate", action="store_true", help="wygeneruj kod Rust do userspace/archiwe/de/<id>")
    args = p.parse_args()
    if args.check or args.generate:
        if not args.project:
            p.error("podaj katalog projektu")
        project = Project.load(args.project)
        try:
            if args.generate:
                target, warnings = install(project)
                print(f"wygenerowano {target}")
            else:
                _, warnings = compile_project(project)
                print("projekt jest poprawny")
        except BuildError as e:
            print(f"błąd: {e}", file=sys.stderr)
            return 1
        for file, line, message in warnings:
            print(f"ostrzeżenie: {file}:{line}: {message}", file=sys.stderr)
        return 0
    from .gui import run

    return run(Path(args.project) if args.project else None)


sys.exit(main())
