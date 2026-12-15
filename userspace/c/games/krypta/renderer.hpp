#ifndef KRYPTA_RENDERER_HPP
#define KRYPTA_RENDERER_HPP

#include <stdint.h>

#include "game.hpp"
#include "kosix/ui.hpp"
#include "textures.hpp"

namespace krypta {

class Renderer {
public:
	~Renderer();
	void draw(kx::Canvas &screen, const Game &game, const Textures &tex, bool minimap, uint64_t now);

private:
	void resize(int width, int height);
	void cast_walls(const Player &p, const Textures &tex);
	void draw_enemies(const Game &game, const Textures &tex, uint64_t now);
	void draw_weapon(const Game &game, uint64_t now);
	void upscale(kx::Canvas &screen);
	void draw_hud(kx::Canvas &screen, const Game &game, uint64_t now);
	void draw_minimap(kx::Canvas &screen, const Game &game);
	void put(int x, int y, uint32_t color);

	uint32_t *frame_ = nullptr;
	double *depth_ = nullptr;
	int width_ = 0;
	int height_ = 0;
};

}

#endif
