/* The C types the Rust ports share with the engine; build.rs runs bindgen
   on this. */
#include "q_shared.h"
#include "qcommon.h"
#include "unzip.h"
#include "cm_local.h"
#include "cm_patch.h"
#include "vm_local.h"
