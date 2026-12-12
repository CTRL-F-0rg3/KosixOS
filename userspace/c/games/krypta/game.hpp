#ifndef KRYPTA_GAME_HPP
#define KRYPTA_GAME_HPP

#include <stdint.h>

namespace krypta {

constexpr int MAX_ENEMIES = 32;

struct Player {
	double x = 0, y = 0;
	double dir_x = -1, dir_y = 0;
	double plane_x = 0, plane_y = 0.66;
	int health = 100;
	int ammo = 50;
	int kills = 0;
	uint64_t last_shot = 0;
	uint64_t hurt_until = 0;
};

struct Enemy {
	double x = 0, y = 0;
	int health = 0;
	bool alive = false;
	uint64_t hit_until = 0;
	uint64_t next_attack = 0;
	double distance = 0;
};

struct Input {
	bool forward = false, back = false;
	bool strafe_left = false, strafe_right = false;
	bool turn_left = false, turn_right = false;
	bool fire = false;
	bool trigger = false;
};

enum class State { Playing, Dead, Won };

class Game {
public:
	void reset();
	void update(const Input &in, double dt, uint64_t now);

	Player player;
	Enemy enemies[MAX_ENEMIES];
	int enemy_count = 0;
	State state = State::Playing;
	uint64_t flash_until = 0;

	int alive_enemies() const;

private:
	void move_player(const Input &in, double dt);
	void turn_player(double angle);
	void fire(uint64_t now);
	void update_enemy(Enemy &e, double dt, uint64_t now);
	bool line_of_sight(double x0, double y0, double x1, double y1) const;
};

}

#endif
