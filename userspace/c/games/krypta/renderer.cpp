#include <math.h>
#include <stdio.h>

#include "map.hpp"
#include "renderer.hpp"

namespace krypta {

constexpr int SCALE = 2;
constexpr int HUD_HEIGHT = 48;
constexpr double FOG_DISTANCE = 14.0;
constexpr uint32_t CEILING = KX_RGB(28, 26, 34);
constexpr uint32_t FLOOR = KX_RGB(58, 50, 44);

Renderer::~Renderer()
{
	delete[] frame_;
	delete[] depth_;
}

void Renderer::resize(int width, int height)
{
	if (width == width_ && height == height_)
		return;
	delete[] frame_;
	delete[] depth_;
	width_ = width;
	height_ = height;
	frame_ = new uint32_t[width * height];
	depth_ = new double[width];
}

void Renderer::put(int x, int y, uint32_t color)
{
	if (x >= 0 && y >= 0 && x < width_ && y < height_)
		frame_[y * width_ + x] = color;
}

static uint32_t fog(uint32_t color, double distance)
{
	int light = 100 - static_cast<int>(distance * 100 / FOG_DISTANCE);
	return kx_shade(color, light < 12 ? 12 : light);
}

void Renderer::cast_walls(const Player &p, const Textures &tex)
{
	for (int y = 0; y < height_; y++) {
		int from_middle = y < height_ / 2 ? height_ / 2 - y : y - height_ / 2;
		int light = 20 + from_middle * 80 / (height_ / 2 + 1);
		uint32_t c = kx_shade(y < height_ / 2 ? CEILING : FLOOR, light);
		for (int x = 0; x < width_; x++)
			frame_[y * width_ + x] = c;
	}
	for (int x = 0; x < width_; x++) {
		double camera = 2.0 * x / width_ - 1;
		double ray_x = p.dir_x + p.plane_x * camera;
		double ray_y = p.dir_y + p.plane_y * camera;
		int map_x = static_cast<int>(p.x), map_y = static_cast<int>(p.y);
		double delta_x = ray_x == 0 ? 1e30 : fabs(1 / ray_x);
		double delta_y = ray_y == 0 ? 1e30 : fabs(1 / ray_y);
		int step_x = ray_x < 0 ? -1 : 1, step_y = ray_y < 0 ? -1 : 1;
		double side_x = (ray_x < 0 ? p.x - map_x : map_x + 1.0 - p.x) * delta_x;
		double side_y = (ray_y < 0 ? p.y - map_y : map_y + 1.0 - p.y) * delta_y;
		int side = 0, kind = 0;
		while (kind == 0) {
			if (side_x < side_y) {
				side_x += delta_x;
				map_x += step_x;
				side = 0;
			} else {
				side_y += delta_y;
				map_y += step_y;
				side = 1;
			}
			kind = wall_at(map_x, map_y);
		}
		double distance = side == 0 ? side_x - delta_x : side_y - delta_y;
		depth_[x] = distance;
		int line = static_cast<int>(height_ / distance);
		int top = height_ / 2 - line / 2, bottom = height_ / 2 + line / 2;
		double wall_x = side == 0 ? p.y + distance * ray_y : p.x + distance * ray_x;
		wall_x -= floor(wall_x);
		int tex_x = static_cast<int>(wall_x * TEX);
		const uint32_t *t = tex.wall[(kind - 1) % TEXTURE_KINDS];
		for (int y = top < 0 ? 0 : top; y < bottom && y < height_; y++) {
			int tex_y = static_cast<int>(static_cast<long>(y - top) * TEX / (line ? line : 1)) & (TEX - 1);
			uint32_t c = fog(t[tex_y * TEX + tex_x], distance);
			frame_[y * width_ + x] = side ? kx_shade(c, 75) : c;
		}
	}
}

void Renderer::draw_enemies(const Game &game, const Textures &tex, uint64_t now)
{
	const Player &p = game.player;
	const Enemy *order[MAX_ENEMIES];
	int n = 0;
	for (int i = 0; i < game.enemy_count; i++)
		if (game.enemies[i].alive)
			order[n++] = &game.enemies[i];
	for (int i = 1; i < n; i++)
		for (int j = i; j > 0 && order[j]->distance > order[j - 1]->distance; j--) {
			const Enemy *tmp = order[j];
			order[j] = order[j - 1];
			order[j - 1] = tmp;
		}
	double inverse = 1.0 / (p.plane_x * p.dir_y - p.dir_x * p.plane_y);
	for (int i = 0; i < n; i++) {
		const Enemy &e = *order[i];
		double rx = e.x - p.x, ry = e.y - p.y;
		double tx = inverse * (p.dir_y * rx - p.dir_x * ry);
		double depth = inverse * (-p.plane_y * rx + p.plane_x * ry);
		if (depth <= 0.1)
			continue;
		int screen_x = static_cast<int>(width_ / 2 * (1 + tx / depth));
		int size = static_cast<int>(height_ / depth);
		int top = height_ / 2 - size / 2, left = screen_x - size / 2;
		bool hit = now < e.hit_until;
		for (int x = left < 0 ? 0 : left; x < left + size && x < width_; x++) {
			if (depth >= depth_[x])
				continue;
			int tex_x = (x - left) * TEX / size;
			for (int y = top < 0 ? 0 : top; y < top + size && y < height_; y++) {
				uint32_t c = tex.enemy[((y - top) * TEX / size) * TEX + tex_x];
				if (c == 0)
					continue;
				put(x, y, hit ? KX_RGB(255, 255, 255) : fog(c, depth));
			}
		}
	}
}

void Renderer::draw_weapon(const Game &game, uint64_t now)
{
	int cx = width_ / 2, base = height_;
	int recoil = now < game.player.last_shot + 120 ? 6 : 0;
	int w = width_ / 10, h = height_ / 4;
	for (int y = 0; y < h; y++)
		for (int x = -w / 2; x < w / 2; x++)
			put(cx + x, base - h + y + recoil, kx_shade(KX_RGB(70, 72, 80), 60 + y * 60 / h));
	if (now < game.flash_until)
		for (int y = -h / 4; y < h / 4; y++)
			for (int x = -h / 4; x < h / 4; x++)
				if (x * x + y * y < h * h / 16)
					put(cx + x, base - h - h / 6 + y, KX_RGB(255, 220, 120));
}

void Renderer::upscale(kx::Canvas &screen)
{
	int view_h = screen.height() - HUD_HEIGHT;
	for (int y = 0; y < view_h; y++) {
		const uint32_t *src = &frame_[(y * height_ / view_h) * width_];
		uint32_t *dst = screen.row(y);
		for (int x = 0; x < screen.width(); x++)
			dst[x] = src[x * width_ / screen.width()];
	}
}

void Renderer::draw_hud(kx::Canvas &screen, const Game &game, uint64_t now)
{
	int top = screen.height() - HUD_HEIGHT;
	const Player &p = game.player;
	screen.fill(0, top, screen.width(), HUD_HEIGHT, KX_RGB(36, 32, 30));
	screen.fill(0, top, screen.width(), 2, KX_RGB(120, 90, 60));
	char text[96];
	snprintf(text, sizeof text, "ZDROWIE %3d   AMUNICJA %2d   ZABICI %d/%d", p.health, p.ammo, p.kills, game.enemy_count);
	screen.text(16, top + 16, text, p.health < 30 ? KX_RGB(255, 90, 80) : KX_RGB(230, 210, 170));
	const char *help = "WASD ruch  strzałki obrót  spacja strzał  Tab mapa";
	screen.text(screen.width() - kx::Canvas::text_width(help) - 16, top + 16, help, KX_RGB(150, 140, 120));
	if (now < p.hurt_until)
		screen.fill(0, 0, screen.width(), top, KX_RGBA(200, 0, 0, 70));
	const char *banner = game.state == State::Dead ? "ZGINĄŁEŚ  (R = od nowa)" : game.state == State::Won ? "KRYPTA OCZYSZCZONA!  (R = od nowa)" : nullptr;
	if (banner != nullptr) {
		int w = kx::Canvas::text_width(banner, 3);
		screen.fill(0, top / 2 - 40, screen.width(), 80, KX_RGBA(0, 0, 0, 160));
		screen.text((screen.width() - w) / 2, top / 2 - 24, banner, KX_RGB(255, 220, 140), 3);
	}
}

void Renderer::draw_minimap(kx::Canvas &screen, const Game &game)
{
	constexpr int CELL = 6;
	int ox = 12, oy = 12;
	screen.fill(ox - 4, oy - 4, MAP_W * CELL + 8, MAP_H * CELL + 8, KX_RGBA(0, 0, 0, 150));
	for (int y = 0; y < MAP_H; y++)
		for (int x = 0; x < MAP_W; x++)
			if (wall_at(x, y))
				screen.fill(ox + x * CELL, oy + y * CELL, CELL, CELL, KX_RGB(150, 140, 120));
	for (int i = 0; i < game.enemy_count; i++)
		if (game.enemies[i].alive)
			screen.circle(ox + static_cast<int>(game.enemies[i].x * CELL), oy + static_cast<int>(game.enemies[i].y * CELL), 2, KX_RGB(230, 60, 50));
	const Player &p = game.player;
	int px = ox + static_cast<int>(p.x * CELL), py = oy + static_cast<int>(p.y * CELL);
	screen.circle(px, py, 3, KX_RGB(90, 220, 120));
	screen.line(px, py, px + static_cast<int>(p.dir_x * 10), py + static_cast<int>(p.dir_y * 10), KX_RGB(90, 220, 120));
}

void Renderer::draw(kx::Canvas &screen, const Game &game, const Textures &tex, bool minimap, uint64_t now)
{
	resize(screen.width() / SCALE, (screen.height() - HUD_HEIGHT) / SCALE);
	cast_walls(game.player, tex);
	draw_enemies(game, tex, now);
	draw_weapon(game, now);
	upscale(screen);
	draw_hud(screen, game, now);
	if (minimap)
		draw_minimap(screen, game);
}

}
