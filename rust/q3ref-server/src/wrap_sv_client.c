/* sv_client.c as built for the oracle, its static functions callable */
#include "server/sv_client.c"

void ref_w_SV_CloseDownload( client_t *cl ) { SV_CloseDownload( cl ); }
qboolean ref_w_SV_IsDownloadablePak( const char *name ) { return SV_IsDownloadablePak( name ); }
void ref_w_SV_VerifyPaks_f( client_t *cl ) { SV_VerifyPaks_f( cl ); }
void ref_w_SV_UpdateUserinfo_f( client_t *cl ) { SV_UpdateUserinfo_f( cl ); }
qboolean ref_w_SV_ClientCommand( client_t *cl, msg_t *msg ) { return SV_ClientCommand( cl, msg ); }
void ref_w_SV_UserMove( client_t *cl, msg_t *msg, qboolean delta ) { SV_UserMove( cl, msg, delta ); }
