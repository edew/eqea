/* unix_shared.c, with accessors for its statics (tests only) */
#include "unix/unix_shared.c"

char *ref_p_cdPath( void ) { return cdPath; }
char *ref_p_installPath( void ) { return installPath; }
char *ref_p_homePath( void ) { return homePath; }
