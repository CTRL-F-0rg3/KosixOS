VERSION=25.0.5.1_2
URL=https://github.com/adoptium/temurin25-binaries/releases/download/jdk-25.0.5.1%2B2/OpenJDK25U-jdk_x64_alpine-linux_hotspot_$VERSION.tar.gz
SHA256=dbd75c6332ad995d20b6e25624b84652ef332d6babee4e9ddac3f36ee38d57be
STAGE=$ROOT/build/root
HOME_DIR=/usr/lib/jvm/java-25
TOOLS="java javac jar jshell javap"
APPS="snake kalkulator minecraft"
APP_SOURCES=$ROOT/userspace/java

install_jdk() {
	local src=$1 home=$STAGE$HOME_DIR
	rm -rf "$home"
	mkdir -p "$home"
	cp -r "$src"/. "$home/"
	rm -rf "$home/jmods" "$home/lib/src.zip" "$home/man" "$home/demo"
	mkdir -p "$STAGE/etc/skel/.java/.userPrefs" "$STAGE/home/kosix/.java/.userPrefs"
}

install_launchers() {
	local out=$WORK/java-launcher
	mkdir -p "$out"
	$TARGET-gcc -O2 -Wall -Wextra -DJDK_HOME="\"$HOME_DIR\"" "$PORTS/java/launcher.c" -o "$out/launcher"
	for name in $TOOLS $APPS; do
		install -Dm755 "$out/launcher" "$STAGE/usr/bin/$name"
	done
}

build_app() {
	local name=$1 main=$2 out=$WORK/java-apps/$1
	rm -rf "$out"
	mkdir -p "$out/classes"
	javac --release 25 -d "$out/classes" "$APP_SOURCES/$name"/*.java
	printf 'Main-Class: %s\nEnable-Native-Access: ALL-UNNAMED\n' "$main" > "$out/manifest"
	jar --create --file "$out/$name.jar" --manifest "$out/manifest" -C "$out/classes" .
	install -Dm644 "$out/$name.jar" "$STAGE/usr/share/java/$name.jar"
}

build() {
	local src
	src=$(unpack "$(fetch "$URL" "$SHA256")" "jdk-25.0.5.1+2")
	install_jdk "$src"
	install_launchers
	build_app snake Snake
	build_app kalkulator Kalkulator
	build_app minecraft Minecraft
}
