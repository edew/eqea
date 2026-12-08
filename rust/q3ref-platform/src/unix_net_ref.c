/* unix_net.c, with accessors for its statics (tests only) */
#include "unix/unix_net.c"

int *ref_p_numIP( void ) { return &numIP; }
byte *ref_p_localIP( void ) { return &localIP[0][0]; }
cvar_t **ref_p_noudp( void ) { return &noudp; }
