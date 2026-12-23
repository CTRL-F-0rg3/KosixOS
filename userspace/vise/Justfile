# W KosixOS biblioteki leżą obok; samodzielnie wskaż je przez KOSIX.
kosix := env("KOSIX", justfile_directory() / "../..")
export XORE_PATH := justfile_directory() / "workshop-gate/lib:" + kosix / "userspace/xore/lib"

default: build

build:
    xore build vise.xore

run:
    xore run vise.xore
