#include <math.h>
#include <stdlib.h>

#include "kosix/draw.h"
#include "textures.hpp"

namespace krypta {

static uint32_t noise(int x, int y, int seed)
{
	uint32_t h = static_cast<uint32_t>(x) * 374761393u + static_cast<uint32_t>(y) * 668265263u + static_cast<uint32_t>(seed) * 2147483647u;
	h = (h ^ (h >> 13)) * 1274126177u;
	return h ^ (h >> 16);
}

static uint32_t grain(uint32_t base, int x, int y, int seed, int depth)
{
	int variation = static_cast<int>(noise(x, y, seed) % static_cast<uint32_t>(depth));
	return kx_shade(base, 100 - depth / 2 + variation);
}

static void bricks(uint32_t *t, uint32_t brick, uint32_t mortar)
{
	for (int y = 0; y < TEX; y++) {
		int row = y / 16;
		for (int x = 0; x < TEX; x++) {
			int shifted = (x + (row % 2) * 16) % TEX;
			bool joint = y % 16 < 2 || shifted % 32 < 2;
			t[y * TEX + x] = joint ? grain(mortar, x, y, 1, 20) : grain(brick, x / 2, y / 2, 2, 30);
		}
	}
}

static void stone(uint32_t *t, uint32_t base)
{
	for (int y = 0; y < TEX; y++) {
		for (int x = 0; x < TEX; x++) {
			int cell = static_cast<int>(noise(x / 21, y / 21, 7) % 30);
			bool edge = x % 21 == 0 || y % 21 == 0;
			uint32_t c = kx_shade(base, 80 + cell);
			t[y * TEX + x] = edge ? kx_shade(c, 55) : grain(c, x, y, 3, 18);
		}
	}
}

static void metal(uint32_t *t, uint32_t base)
{
	for (int y = 0; y < TEX; y++) {
		for (int x = 0; x < TEX; x++) {
			bool rivet = (x % 32 - 4) * (x % 32 - 4) + (y % 32 - 4) * (y % 32 - 4) < 5;
			bool seam = x % 32 == 0 || y % 32 == 0;
			uint32_t c = grain(base, x, y / 4, 5, 14);
			t[y * TEX + x] = rivet ? kx_shade(base, 150) : seam ? kx_shade(base, 50) : c;
		}
	}
}

static void demon(uint32_t *t)
{
	const double cx = TEX / 2.0;
	for (int y = 0; y < TEX; y++) {
		for (int x = 0; x < TEX; x++) {
			double dx = (x - cx) / 22.0, dy = (y - 36) / 26.0;
			bool body = dx * dx + dy * dy < 1.0;
			bool horn = y < 18 && y > 4 && (abs(x - 18) < (18 - y) / 4 + 1 || abs(x - 46) < (18 - y) / 4 + 1);
			bool eye = y > 24 && y < 30 && (abs(x - 24) < 3 || abs(x - 40) < 3);
			bool mouth = y > 40 && y < 44 && abs(x - 32) < 9;
			uint32_t c = 0;
			if (body || horn)
				c = grain(KX_RGB(150, 40, 30), x, y, 9, 30);
			if (eye)
				c = KX_RGB(255, 230, 60);
			if (mouth)
				c = KX_RGB(40, 0, 0);
			t[y * TEX + x] = c;
		}
	}
}

void Textures::generate()
{
	bricks(wall[0], KX_RGB(130, 60, 45), KX_RGB(90, 85, 80));
	bricks(wall[1], KX_RGB(120, 120, 130), KX_RGB(60, 60, 64));
	stone(wall[2], KX_RGB(95, 110, 85));
	metal(wall[3], KX_RGB(80, 95, 120));
	demon(enemy);
}

}
