#include <stdio.h>
#include <stdlib.h>

#include "sys/wallpaper.hpp"

int main(int argc, char **argv) {
	if (argc < 4) {
		fprintf(stderr, "użycie: wallgen <konfiguracja> <szerokość> <wysokość>\n");
		return 1;
	}
	sys::Wallpaper wp = sys::Wallpaper::parse(argv[1]);
	sys::Image img = wp.render(atoi(argv[2]), atoi(argv[3]));
	printf("P6\n%d %d\n255\n", img.width, img.height);
	for (int y = 0; y < img.height; y++)
		for (int x = 0; x < img.width; x++) {
			uint32_t p = img.at(x, y);
			unsigned char rgb[3] = {(unsigned char)(p >> 16), (unsigned char)(p >> 8), (unsigned char)p};
			fwrite(rgb, 1, 3, stdout);
		}
	return 0;
}
