#ifndef KOSIX_KASAN_H
#define KOSIX_KASAN_H

#define kasan_check_read(p, size) ((void)(p), (void)(size))
#define kasan_check_write(p, size) ((void)(p), (void)(size))

#endif
