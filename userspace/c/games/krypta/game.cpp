#include <math.h>

#include "game.hpp"
#include "map.hpp"

namespace krypta {

constexpr double MOVE_SPEED = 3.2;
constexpr double TURN_SPEED = 2.6;
constexpr double PLAYER_RADIUS = 0.25;
constexpr double ENEMY_SPEED = 1.4;
constexpr double ENEMY_REACH = 0.9;
constexpr double SHOT_SPREAD = 0.12;
constexpr int ENEMY_HEALTH = 3;
constexpr int ENEMY_DAMAGE = 8;
constexpr uint64_t ENEMY_ATTACK_MS = 900;
constexpr uint64_t SHOT_COOLDOWN_MS = 280;
constexpr uint64_t FLASH_MS = 80;
constexpr uint64_t HIT_MS = 150;

void Game::reset()
{
	player = Player{};
	enemy_count = 0;
	state = State::Playing;
	for (int y = 0; y < MAP_H; y++) {
		for (int x = 0; x < MAP_W; x++) {
			char c = LEVEL[y][x];
			if (c == 'p') {
				player.x = x + 0.5;
				player.y = y + 0.5;
			} else if (c == 'e' && enemy_count < MAX_ENEMIES) {
				Enemy &e = enemies[enemy_count++];
				e = Enemy{};
				e.x = x + 0.5;
				e.y = y + 0.5;
				e.health = ENEMY_HEALTH;
				e.alive = true;
			}
		}
	}
}

int Game::alive_enemies() const
{
	int n = 0;
	for (int i = 0; i < enemy_count; i++)
		n += enemies[i].alive;
	return n;
}

void Game::turn_player(double angle)
{
	Player &p = player;
	double c = cos(angle), s = sin(angle);
	double dx = p.dir_x, px = p.plane_x;
	p.dir_x = dx * c - p.dir_y * s;
	p.dir_y = dx * s + p.dir_y * c;
	p.plane_x = px * c - p.plane_y * s;
	p.plane_y = px * s + p.plane_y * c;
}

static bool blocked(double x, double y)
{
	return solid(x - PLAYER_RADIUS, y - PLAYER_RADIUS) || solid(x + PLAYER_RADIUS, y - PLAYER_RADIUS) ||
	       solid(x - PLAYER_RADIUS, y + PLAYER_RADIUS) || solid(x + PLAYER_RADIUS, y + PLAYER_RADIUS);
}

void Game::move_player(const Input &in, double dt)
{
	Player &p = player;
	double forward = (in.forward ? 1 : 0) - (in.back ? 1 : 0);
	double side = (in.strafe_right ? 1 : 0) - (in.strafe_left ? 1 : 0);
	double mx = (p.dir_x * forward - p.dir_y * side) * MOVE_SPEED * dt;
	double my = (p.dir_y * forward + p.dir_x * side) * MOVE_SPEED * dt;
	if (!blocked(p.x + mx, p.y))
		p.x += mx;
	if (!blocked(p.x, p.y + my))
		p.y += my;
	double turn = (in.turn_right ? 1 : 0) - (in.turn_left ? 1 : 0);
	if (turn != 0)
		turn_player(turn * TURN_SPEED * dt);
}

bool Game::line_of_sight(double x0, double y0, double x1, double y1) const
{
	double dx = x1 - x0, dy = y1 - y0;
	double len = sqrt(dx * dx + dy * dy);
	int steps = static_cast<int>(len * 8) + 1;
	for (int i = 1; i < steps; i++) {
		double t = static_cast<double>(i) / steps;
		if (solid(x0 + dx * t, y0 + dy * t))
			return false;
	}
	return true;
}

void Game::fire(uint64_t now)
{
	Player &p = player;
	if (p.ammo == 0 || now < p.last_shot + SHOT_COOLDOWN_MS)
		return;
	p.ammo--;
	p.last_shot = now;
	flash_until = now + FLASH_MS;
	Enemy *target = nullptr;
	double best = 1e9;
	for (int i = 0; i < enemy_count; i++) {
		Enemy &e = enemies[i];
		if (!e.alive)
			continue;
		double ex = e.x - p.x, ey = e.y - p.y;
		double dist = sqrt(ex * ex + ey * ey);
		double along = (ex * p.dir_x + ey * p.dir_y) / dist;
		double across = fabs(ex * p.dir_y - ey * p.dir_x) / dist;
		if (along <= 0 || across > SHOT_SPREAD + 0.3 / dist || dist >= best)
			continue;
		if (!line_of_sight(p.x, p.y, e.x, e.y))
			continue;
		best = dist;
		target = &e;
	}
	if (target == nullptr)
		return;
	target->hit_until = now + HIT_MS;
	if (--target->health <= 0) {
		target->alive = false;
		p.kills++;
	}
}

void Game::update_enemy(Enemy &e, double dt, uint64_t now)
{
	Player &p = player;
	double dx = p.x - e.x, dy = p.y - e.y;
	e.distance = sqrt(dx * dx + dy * dy);
	if (!e.alive || !line_of_sight(e.x, e.y, p.x, p.y))
		return;
	if (e.distance > ENEMY_REACH) {
		double step = ENEMY_SPEED * dt / e.distance;
		if (!solid(e.x + dx * step, e.y))
			e.x += dx * step;
		if (!solid(e.x, e.y + dy * step))
			e.y += dy * step;
		return;
	}
	if (now >= e.next_attack) {
		e.next_attack = now + ENEMY_ATTACK_MS;
		p.health -= ENEMY_DAMAGE;
		p.hurt_until = now + HIT_MS * 2;
	}
}

void Game::update(const Input &in, double dt, uint64_t now)
{
	if (state != State::Playing)
		return;
	move_player(in, dt);
	if (in.fire || in.trigger)
		fire(now);
	for (int i = 0; i < enemy_count; i++)
		update_enemy(enemies[i], dt, now);
	if (player.health <= 0) {
		player.health = 0;
		state = State::Dead;
	} else if (alive_enemies() == 0) {
		state = State::Won;
	}
}

}
