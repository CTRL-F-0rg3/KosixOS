#ifndef KRYPTA_TEXTURES_HPP
#define KRYPTA_TEXTURES_HPP

#include <stdint.h>

namespace krypta {

constexpr int TEX = 64;
constexpr int TEXTURE_KINDS = 4;

struct Textures {
	uint32_t wall[TEXTURE_KINDS][TEX * TEX];
	uint32_t enemy[TEX * TEX];
	void generate();
};

}

#endif
