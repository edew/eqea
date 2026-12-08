/* sv_net_chan.c as built for the oracle, its static functions callable */
#include "server/sv_net_chan.c"

void ref_w_SV_Netchan_Encode( client_t *client, msg_t *msg ) { SV_Netchan_Encode( client, msg ); }
void ref_w_SV_Netchan_Decode( client_t *client, msg_t *msg ) { SV_Netchan_Decode( client, msg ); }
