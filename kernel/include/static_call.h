#ifndef KOSIX_STATIC_CALL_H
#define KOSIX_STATIC_CALL_H

#define DEFINE_STATIC_CALL(name, func) __typeof__(func) name __attribute__((unused))
#define static_call(name)              (name)

#endif /* KOSIX_STATIC_CALL_H */
