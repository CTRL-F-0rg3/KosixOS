#include <stdio.h>

#include "game.hpp"
#include "kosix/ui.hpp"
#include "renderer.hpp"
#include "textures.hpp"

using namespace krypta;

constexpr int WINDOW_W = 960;
constexpr int WINDOW_H = 620;
constexpr uint64_t FRAME_MS = 16;

static Textures textures;

static void apply_key(Input &in, const kx::Event &ev, bool &minimap, Game &game)
{
	bool down = ev.pressed;
	switch (ev.key) {
	case KX_KEY_W:
		in.forward = down;
		break;
	case KX_KEY_S:
		in.back = down;
		break;
	case KX_KEY_A:
		in.strafe_left = down;
		break;
	case KX_KEY_D:
		in.strafe_right = down;
		break;
	case KX_KEY_UP:
		in.forward = down;
		break;
	case KX_KEY_DOWN:
		in.back = down;
		break;
	case KX_KEY_LEFT:
		in.turn_left = down;
		break;
	case KX_KEY_RIGHT:
		in.turn_right = down;
		break;
	case KX_KEY_SPACE:
	case KX_KEY_LCTRL:
		in.fire = down;
		if (down && !ev.repeat)
			in.trigger = true;
		break;
	case KX_KEY_TAB:
		if (down && !ev.repeat)
			minimap = !minimap;
		break;
	case KX_KEY_R:
		if (down && game.state != State::Playing)
			game.reset();
		break;
	default:
		break;
	}
}

int main()
{
	kx::Window window(WINDOW_W, WINDOW_H, "Krypta");
	if (!window.ok()) {
		fprintf(stderr, "krypta: brak kompozytora loom\n");
		return 1;
	}
	textures.generate();
	Game game;
	game.reset();
	Renderer renderer;
	Input input;
	bool minimap = false;
	uint64_t last = kx::now_ms();
	while (!window.closed()) {
		kx::Event ev;
		while (window.next_event(ev)) {
			if (ev.type == KX_EVENT_KEY)
				apply_key(input, ev, minimap, game);
			if (ev.type == KX_EVENT_KEY && ev.pressed && ev.key == KX_KEY_ESCAPE)
				return 0;
		}
		uint64_t now = kx::now_ms();
		double dt = (now - last) / 1000.0;
		last = now;
		game.update(input, dt > 0.1 ? 0.1 : dt, now);
		input.trigger = false;
		kx::Canvas canvas = window.canvas();
		renderer.draw(canvas, game, textures, minimap, now);
		window.present();
		uint64_t spent = kx::now_ms() - now;
		if (spent < FRAME_MS)
			kx::sleep_ms(FRAME_MS - spent);
	}
	return 0;
}
