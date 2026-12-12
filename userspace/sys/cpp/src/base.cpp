#include <stdarg.h>
#include <stdio.h>

#include "kosix/sys.h"
#include "sys/base.hpp"

namespace sys {

static int lower(int c) { return c >= 'A' && c <= 'Z' ? c + 32 : c; }

bool Str::contains_ci(const char *needle) const
{
	size_t n = strlen(needle);
	if (n == 0)
		return true;
	for (size_t i = 0; i + n <= size(); i++) {
		size_t k = 0;
		while (k < n && lower((unsigned char)c_str()[i + k]) == lower((unsigned char)needle[k]))
			k++;
		if (k == n)
			return true;
	}
	return false;
}

Str Str::format(const char *fmt, ...)
{
	char buf[512];
	va_list ap;
	va_start(ap, fmt);
	int n = vsnprintf(buf, sizeof buf, fmt, ap);
	va_end(ap);
	return Str(buf, (size_t)clamp(n, 0, (int)sizeof buf - 1));
}

Color mix(Color a, Color b, int t)
{
	t = clamp(t, 0, 255);
	Color out = 0;
	for (int s = 0; s < 32; s += 8) {
		uint32_t x = (a >> s) & 0xFF, y = (b >> s) & 0xFF;
		out |= ((x * (255 - t) + y * t) / 255) << s;
	}
	return out;
}

Color lighten(Color c, int t) { return mix(c, with_alpha(0xFFFFFF, alpha(c)), t); }
Color darken(Color c, int t) { return mix(c, with_alpha(0, alpha(c)), t); }

int luma(Color c) { return (int)(((c >> 16) & 0xFF) * 299 + ((c >> 8) & 0xFF) * 587 + (c & 0xFF) * 114) / 1000; }

Color parse_color(const char *s, Color fallback)
{
	while (*s == ' ')
		s++;
	if (*s != '#')
		return fallback;
	char *end;
	unsigned long v = strtoul(s + 1, &end, 16);
	size_t len = (size_t)(end - s - 1);
	if (len == 6)
		return rgb((uint32_t)v);
	if (len == 8)
		return (uint32_t)((v & 0xFF) << 24 | v >> 8);
	return fallback;
}

uint64_t now_ms() { return kx_time_ms(); }
void sleep_ms(uint64_t ms) { kx_sleep_ms(ms); }

Vec<uint8_t> read_bytes(const char *path, bool *ok)
{
	Vec<uint8_t> out;
	FILE *f = fopen(path, "rb");
	if (ok)
		*ok = f != nullptr;
	if (!f)
		return out;
	uint8_t buf[16384];
	size_t n;
	while ((n = fread(buf, 1, sizeof buf, f)) > 0) {
		out.reserve(out.size() + n);
		for (size_t i = 0; i < n; i++)
			out.push(buf[i]);
	}
	fclose(f);
	return out;
}

Str read_file(const char *path, bool *ok)
{
	Vec<uint8_t> bytes = read_bytes(path, ok);
	return Str((const char *)bytes.data(), bytes.size());
}

static Str trimmed(const char *s, size_t n)
{
	while (n > 0 && (*s == ' ' || *s == '\t'))
		s++, n--;
	while (n > 0 && (s[n - 1] == ' ' || s[n - 1] == '\t' || s[n - 1] == '\r'))
		n--;
	return Str(s, n);
}

Vec<KeyValue> parse_config(const char *text)
{
	Vec<KeyValue> out;
	while (*text) {
		const char *end = strchr(text, '\n');
		size_t len = end ? (size_t)(end - text) : strlen(text);
		Str line = trimmed(text, len);
		const char *eq = strchr(line.c_str(), '=');
		if (line.c_str()[0] != '#' && eq)
			out.push({trimmed(line.c_str(), (size_t)(eq - line.c_str())), trimmed(eq + 1, strlen(eq + 1))});
		text += len + (end ? 1 : 0);
	}
	return out;
}

}
