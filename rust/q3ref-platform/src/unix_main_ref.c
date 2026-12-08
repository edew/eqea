/* unix_main.c, with accessors for its statics (tests only) */
#include "unix/unix_main.c"

cvar_t **ref_p_ttycon( void ) { return &ttycon; }
qboolean *ref_p_ttycon_on( void ) { return &ttycon_on; }
int *ref_p_ttycon_hide( void ) { return &ttycon_hide; }
int *ref_p_tty_erase( void ) { return &tty_erase; }
int *ref_p_tty_eof( void ) { return &tty_eof; }
field_t *ref_p_tty_con( void ) { return &tty_con; }
field_t *ref_p_ttyEditLines( void ) { return ttyEditLines; }
int *ref_p_hist_current( void ) { return &hist_current; }
int *ref_p_hist_count( void ) { return &hist_count; }

/* layouts the Rust side must match */
int ref_sizeof_sysEvent_t( void ) { return sizeof( sysEvent_t ); }
int ref_sizeof_netadr_t( void ) { return sizeof( netadr_t ); }
int ref_sizeof_field_t( void ) { return sizeof( field_t ); }
int ref_sizeof_msg_t( void ) { return sizeof( msg_t ); }
int ref_sizeof_cvar_t( void ) { return sizeof( cvar_t ); }
int ref_max_ospath( void ) { return MAX_OSPATH; }
