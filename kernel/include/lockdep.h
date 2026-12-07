#ifndef KOSIX_LOCKDEP_H
#define KOSIX_LOCKDEP_H

#define lockdep_assert_held(l)          do { (void)(l); } while (0)
#define lockdep_assert_rq_held(rq)      do { (void)(rq); } while (0)
#define might_sleep()                   do { } while (0)

#endif /* KOSIX_LOCKDEP_H */
