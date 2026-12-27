#include "mbx.h"
#include <math.h>
#include <stdio.h>
#include <stdlib.h>

static void *create(const char *assets, const char *cache) {
    (void)assets; (void)cache;
    return calloc(1, sizeof(unsigned));
}

static int32_t call(void *instance, const char *method, const uint8_t *bytes,
                    uintptr_t length, MbxWrite emit, void *sink) {
    if (!strcmp(method,"echo")) return emit(sink, bytes, length);
    if (strcmp(method,"measure") || length<3 || bytes[0]!='[' || bytes[length-1]!=']') return -1;
    double peak=0, power=0;
    size_t count=0;
    // This method accepts the compact JSON numeric arrays produced by serde_json.
    for (size_t i=1; i<length-1;) {
        size_t start=i;
        while(i<length-1 && bytes[i]!=',') ++i;
        char token[64], *end=NULL;
        if (i==start || i-start>=sizeof(token)) return -2;
        memcpy(token,bytes+start,i-start);
        token[i-start]=0;
        double v=strtod(token,&end);
        if (end!=token+i-start || !isfinite(v) || fabs(v)>1) return -2;
        peak=fmax(peak,fabs(v));
        power+=v*v;
        ++count;
        ++i;
    }
    if (!count) return -2;
    char result[160];
    int n=snprintf(result,sizeof(result),"{\"peak\":%.6f,\"rms\":%.6f,\"calls\":%u}",
        peak,sqrt(power/count),++*(unsigned*)instance);
    return n>0 && n<(int)sizeof(result) ? emit(sink,(const uint8_t*)result,n) : -3;
}
static const MbxService service={2,sizeof(MbxService),create,free,call};
MBX_EXPORT_TABLE("mbx.service",service)
