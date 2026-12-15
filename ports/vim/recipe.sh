VERSION=9.2.1499
URL=https://github.com/vim/vim/archive/refs/tags/v$VERSION.tar.gz
SHA256=73e0b926861577e963a4208c0cf0b7f1c6727d15f75f917e44ca6e549e17485c
STAGE=$ROOT/build/root

build() {
	local src
	src=$(unpack "$(fetch $URL $SHA256)" vim-$VERSION)
	overlay vim "$src"
	cd "$src/src"
	cross_env
	export vim_cv_toupper_broken=no vim_cv_terminfo=yes vim_cv_tgetent=zero vim_cv_getcwd_broken=no \
		vim_cv_stat_ignores_slash=no vim_cv_memmove_handles_overlap=yes vim_cv_bcopy_handles_overlap=yes \
		vim_cv_memcpy_handles_overlap=yes vim_cv_tty_group=world vim_cv_tty_mode=0620 ac_cv_sizeof_int=4 \
		ac_cv_small_wchar_t=no ac_cv_func_setpgid=no vim_cv_timer_create=no vim_cv_timer_create_works=no
	./configure --host=x86_64-linux-musl --build="$(gcc -dumpmachine)" --prefix=/usr --with-features=huge \
		--enable-gui=no --without-x --disable-nls --disable-netbeans --disable-channel --disable-terminal \
		--disable-gpm --disable-sysmouse --disable-libsodium --disable-acl --disable-selinux --disable-xattr \
		--disable-canberra --disable-smack --with-tlib=ncursesw --with-compiledby=KosixOS >/dev/null
	make -j"$JOBS" >/dev/null
	make DESTDIR="$STAGE" installvimbin installrtbase installmacros installtools installpack STRIP=strip >/dev/null
	rm -rf "$STAGE/usr/share/vim/vim92/tutor" "$STAGE/usr/share/vim/vim92/lang" "$STAGE/usr/share/vim/vim92/spell" \
		"$STAGE/usr/share/vim/vim92/print" "$STAGE/usr/share/vim/vim92/macros" "$STAGE/usr/share/vim/vim92/tools"
	rm -f "$STAGE/usr/bin/vi"
	cp "$STAGE/usr/bin/vim" "$STAGE/usr/bin/vi"
	install -Dm644 "$PORTS/vim/vimrc" "$STAGE/usr/share/vim/vimrc"
}
