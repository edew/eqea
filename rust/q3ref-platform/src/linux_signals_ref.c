/* linux_signals.c, with accessors for its statics (tests only) */
#include "unix/linux_signals.c"

qboolean *ref_p_signalcaught( void ) { return &signalcaught; }
