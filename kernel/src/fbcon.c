#include "fbcon.h"
#include "font8x16.h"
#include "kstring.h"

#define MAX_COLS 256
#define MAX_ROWS 64
#define FG 0x00B8B8C8U
#define FG_HI 0x00FFFFFFU
#define BG 0x00000000U
#define PANIC_BG 0x00600010U

static volatile uint32_t *g_fb;
static uint64_t g_w, g_h, g_stride;
static uint64_t g_top;
static unsigned g_cols, g_rows;
static unsigned g_cx, g_cy;
static bool g_active;
static bool g_panic;

static uint32_t g_text[MAX_ROWS][MAX_COLS];
static uint32_t g_cp;
static unsigned g_utf_left;

static const uint8_t *glyph(uint32_t cp) {
  if (cp >= 0x20 && cp < 0x7F) return g_font_bits[cp - 0x20];
  for (unsigned i = 0x7F - 0x20; i < FONT_GLYPHS; i++) {
    if (g_font_codepoints[i] == cp) return g_font_bits[i];
  }
  return g_font_bits['?' - 0x20];
}

static void draw_cell(unsigned col, unsigned row, uint32_t cp) {
  uint64_t x0 = (uint64_t)col * FONT_W;
  uint64_t y0 = g_top + (uint64_t)row * FONT_H;
  if (x0 + FONT_W > g_w || y0 + FONT_H > g_h) return;
  const uint8_t *g = glyph(cp ? cp : ' ');
  uint32_t fg = g_panic ? FG_HI : FG;
  uint32_t bg = g_panic ? PANIC_BG : BG;
  for (unsigned y = 0; y < FONT_H; y++) {
    volatile uint32_t *line = g_fb + (y0 + y) * g_stride + x0;
    uint8_t bits = g[y];
    for (unsigned x = 0; x < FONT_W; x++) line[x] = (bits & (0x80U >> x)) ? fg : bg;
  }
}

static void redraw(void) {
  for (unsigned r = 0; r < g_rows; r++) {
    for (unsigned c = 0; c < g_cols; c++) draw_cell(c, r, g_text[r][c]);
  }
}

static void newline(void) {
  g_cx = 0;
  if (++g_cy < g_rows) return;
  memmove(g_text[0], g_text[1], sizeof(g_text[0]) * (g_rows - 1));
  memset(g_text[g_rows - 1], 0, sizeof(g_text[0]));
  g_cy = g_rows - 1;
  redraw();
}

static void layout(uint64_t top) {
  g_top = top;
  g_cols = (unsigned)(g_w / FONT_W);
  g_rows = (unsigned)((g_h - top) / FONT_H);
  if (g_cols > MAX_COLS) g_cols = MAX_COLS;
  if (g_rows > MAX_ROWS) g_rows = MAX_ROWS;
}

void fbcon_init(volatile uint32_t *fb, uint64_t width, uint64_t height, uint64_t pitch, uint64_t top) {
  if (fb == 0 || width < FONT_W * 20 || height <= top + FONT_H * 2) return;
  g_fb = fb;
  g_w = width;
  g_h = height;
  g_stride = pitch / 4;
  layout(top);
  g_cx = g_cy = 0;
  memset(g_text, 0, sizeof(g_text));
  g_active = true;
}

static void put_cp(uint32_t cp) {
  if (cp == '\n') {
    newline();
    return;
  }
  if (cp == '\r') {
    g_cx = 0;
    return;
  }
  if (cp == '\t') cp = ' ';
  if (cp < 0x20) return;
  if (g_cx >= g_cols) newline();
  g_text[g_cy][g_cx] = cp;
  draw_cell(g_cx, g_cy, cp);
  g_cx++;
}

void fbcon_putc(char ch) {
  if (!g_active) return;
  uint8_t c = (uint8_t)ch;
  if (g_utf_left > 0 && (c & 0xC0) == 0x80) {
    g_cp = (g_cp << 6) | (c & 0x3F);
    if (--g_utf_left == 0) put_cp(g_cp);
    return;
  }
  g_utf_left = 0;
  if (c < 0x80) {
    put_cp(c);
  } else if ((c & 0xE0) == 0xC0) {
    g_cp = c & 0x1F;
    g_utf_left = 1;
  } else if ((c & 0xF0) == 0xE0) {
    g_cp = c & 0x0F;
    g_utf_left = 2;
  } else if ((c & 0xF8) == 0xF0) {
    g_cp = c & 0x07;
    g_utf_left = 3;
  }
}

void fbcon_release(void) { g_active = false; }

void fbcon_panic_screen(void) {
  if (g_fb == 0) return;
  g_panic = true;
  for (uint64_t y = 0; y < g_h; y++) {
    for (uint64_t x = 0; x < g_w; x++) g_fb[y * g_stride + x] = PANIC_BG;
  }
  /* Keep the tail of the log: it usually explains the panic. */
  unsigned keep = g_cy + 1;
  uint32_t saved[16][MAX_COLS];
  unsigned n = keep < 16 ? keep : 16;
  for (unsigned i = 0; i < n; i++) memcpy(saved[i], g_text[keep - n + i], sizeof(saved[i]));
  layout(FONT_H);
  memset(g_text, 0, sizeof(g_text));
  for (unsigned i = 0; i < n && i < g_rows; i++) memcpy(g_text[i], saved[i], sizeof(saved[i]));
  g_cy = n < g_rows ? n : g_rows - 1;
  g_cx = 0;
  g_active = true;
  redraw();
}

static void glyph_at(uint64_t x0, uint64_t y0, uint32_t cp, uint32_t fg, uint32_t bg) {
  if (x0 + FONT_W > g_w || y0 + FONT_H > g_h) return;
  const uint8_t *g = glyph(cp ? cp : ' ');
  for (unsigned y = 0; y < FONT_H; y++) {
    volatile uint32_t *line = g_fb + (y0 + y) * g_stride + x0;
    uint8_t bits = g[y];
    for (unsigned x = 0; x < FONT_W; x++) line[x] = (bits & (0x80U >> x)) ? fg : bg;
  }
}

static uint32_t next_cp(const char **s) {
  const uint8_t *p = (const uint8_t *)*s;
  uint32_t cp = *p++;
  unsigned more = 0;
  if (cp >= 0xF0) { cp &= 0x07; more = 3; }
  else if (cp >= 0xE0) { cp &= 0x0F; more = 2; }
  else if (cp >= 0xC0) { cp &= 0x1F; more = 1; }
  while (more-- && (*p & 0xC0) == 0x80) cp = (cp << 6) | (*p++ & 0x3F);
  *s = (const char *)p;
  return cp;
}

void fbcon_box(const char *text) {
  if (g_fb == 0 || g_panic) return;
  const uint32_t bg = 0x00500010U, border = 0x00FF5060U, fg = 0x00FFFFFFU, title = 0x00FFD040U;
  unsigned max_cols = (unsigned)(g_w / FONT_W) - 4;
  unsigned max_rows = (unsigned)(g_h / FONT_H) - 4;
  if (max_cols > 110) max_cols = 110;
  /* measure (lines wrap at max_cols) */
  unsigned rows = 1, cols = 0, col = 0;
  for (const char *s = text; *s;) {
    uint32_t cp = next_cp(&s);
    if (cp == '\n' || col == max_cols) { rows++; col = 0; if (cp == '\n') continue; }
    if (++col > cols) cols = col;
  }
  if (rows > max_rows) rows = max_rows;
  uint64_t x0 = FONT_W * 2, y0 = FONT_H * 2;
  uint64_t w = (uint64_t)(cols + 2) * FONT_W, h = (uint64_t)(rows + 1) * FONT_H;
  for (uint64_t y = 0; y < h && y0 + y < g_h; y++) {
    for (uint64_t x = 0; x < w && x0 + x < g_w; x++) {
      bool edge = y < 2 || x < 2 || y >= h - 2 || x >= w - 2;
      g_fb[(y0 + y) * g_stride + x0 + x] = edge ? border : bg;
    }
  }
  unsigned row = 0;
  col = 0;
  for (const char *s = text; *s && row < rows;) {
    uint32_t cp = next_cp(&s);
    if (cp == '\n' || col == max_cols) {
      row++;
      col = 0;
      if (cp == '\n') continue;
      if (row >= rows) break;
    }
    if (cp == '\t') cp = ' ';
    glyph_at(x0 + (uint64_t)(col + 1) * FONT_W, y0 + FONT_H / 2 + (uint64_t)row * FONT_H, cp, row == 0 ? title : fg, bg);
    col++;
  }
}
