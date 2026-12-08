/* cl_keys.c as the oracle builds it (renamed by rename.h), with accessors for
   its static state that the comparison tests read and set. */
#include "cl_keys.c"

/* keys[] and keynames[] are global (ref_keys, ref_keynames); the only
   static is Key_KeynumToString's tinystr, which the tests read through
   the returned pointer. Nothing else to expose. */
