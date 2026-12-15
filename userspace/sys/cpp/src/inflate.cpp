#include "sys/base.hpp"

namespace sys {

namespace {

struct Huffman {
	uint16_t counts[16];
	uint16_t symbols[320];
};

struct Reader {
	const uint8_t *data;
	size_t size;
	size_t pos = 0;
	uint32_t bits = 0;
	int count = 0;
	bool bad = false;

	uint32_t take(int n)
	{
		while (count < n) {
			if (pos >= size) {
				bad = true;
				return 0;
			}
			bits |= (uint32_t)data[pos++] << count;
			count += 8;
		}
		uint32_t v = bits & ((1u << n) - 1);
		bits >>= n;
		count -= n;
		return v;
	}

	int decode(const Huffman &h)
	{
		int code = 0, first = 0, index = 0;
		for (int len = 1; len < 16; len++) {
			code |= (int)take(1);
			int c = h.counts[len];
			if (code - c < first)
				return h.symbols[index + (code - first)];
			index += c;
			first += c;
			first <<= 1;
			code <<= 1;
			if (bad)
				return -1;
		}
		bad = true;
		return -1;
	}
};

void build(Huffman &h, const uint8_t *lengths, int n)
{
	memset(h.counts, 0, sizeof h.counts);
	for (int i = 0; i < n; i++)
		h.counts[lengths[i]]++;
	h.counts[0] = 0;
	uint16_t offs[16] = {};
	for (int i = 1; i < 16; i++)
		offs[i] = offs[i - 1] + h.counts[i - 1];
	for (int i = 0; i < n; i++)
		if (lengths[i])
			h.symbols[offs[lengths[i]]++] = (uint16_t)i;
}

const uint16_t LEN_BASE[] = {3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258};
const uint8_t LEN_EXTRA[] = {0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0};
const uint16_t DIST_BASE[] = {1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577};
const uint8_t DIST_EXTRA[] = {0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13};

bool block(Reader &r, Vec<uint8_t> &out, const Huffman &lit, const Huffman &dist)
{
	for (;;) {
		int sym = r.decode(lit);
		if (sym < 0 || r.bad)
			return false;
		if (sym < 256) {
			out.push((uint8_t)sym);
		} else if (sym == 256) {
			return true;
		} else {
			sym -= 257;
			if (sym >= 29)
				return false;
			size_t len = LEN_BASE[sym] + r.take(LEN_EXTRA[sym]);
			int d = r.decode(dist);
			if (d < 0 || d >= 30)
				return false;
			size_t back = DIST_BASE[d] + r.take(DIST_EXTRA[d]);
			if (back > out.size())
				return false;
			size_t from = out.size() - back;
			out.reserve(out.size() + len);
			for (size_t i = 0; i < len; i++)
				out.push(out[from + i]);
		}
	}
}

}

bool inflate_zlib(const uint8_t *data, size_t size, Vec<uint8_t> &out)
{
	if (size < 2 || (data[0] & 0x0F) != 8)
		return false;
	Reader r{data + 2, size - 2};
	Huffman lit, dist;
	for (bool last = false; !last;) {
		last = r.take(1);
		int type = (int)r.take(2);
		if (type == 0) {
			r.bits = 0, r.count = 0;
			if (r.pos + 4 > r.size)
				return false;
			size_t len = r.data[r.pos] | r.data[r.pos + 1] << 8;
			r.pos += 4;
			if (r.pos + len > r.size)
				return false;
			for (size_t i = 0; i < len; i++)
				out.push(r.data[r.pos + i]);
			r.pos += len;
		} else if (type == 1) {
			uint8_t l[288];
			for (int i = 0; i < 288; i++)
				l[i] = i < 144 ? 8 : i < 256 ? 9 : i < 280 ? 7 : 8;
			build(lit, l, 288);
			uint8_t d[30];
			memset(d, 5, sizeof d);
			build(dist, d, 30);
			if (!block(r, out, lit, dist))
				return false;
		} else if (type == 2) {
			int hlit = (int)r.take(5) + 257, hdist = (int)r.take(5) + 1, hclen = (int)r.take(4) + 4;
			static const uint8_t ORDER[19] = {16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15};
			uint8_t cl[19] = {};
			for (int i = 0; i < hclen; i++)
				cl[ORDER[i]] = (uint8_t)r.take(3);
			Huffman code;
			build(code, cl, 19);
			uint8_t lengths[320] = {};
			for (int n = 0; n < hlit + hdist;) {
				int sym = r.decode(code);
				if (sym < 0)
					return false;
				if (sym < 16) {
					lengths[n++] = (uint8_t)sym;
				} else {
					int repeat = 0;
					uint8_t value = 0;
					if (sym == 16) {
						if (n == 0)
							return false;
						value = lengths[n - 1];
						repeat = 3 + (int)r.take(2);
					} else if (sym == 17) {
						repeat = 3 + (int)r.take(3);
					} else {
						repeat = 11 + (int)r.take(7);
					}
					if (n + repeat > hlit + hdist)
						return false;
					while (repeat--)
						lengths[n++] = value;
				}
			}
			build(lit, lengths, hlit);
			build(dist, lengths + hlit, hdist);
			if (!block(r, out, lit, dist))
				return false;
		} else {
			return false;
		}
		if (r.bad)
			return false;
	}
	return true;
}

}
