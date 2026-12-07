#ifndef mutex_H
#define mutex_H

struct mutex {
    int locked;
    struct task *owner;
};
#endif 
