// Build-time Shader Model 5 compiler. No shader compilation on the render thread.
#include <windows.h>
#include <d3dcompiler.h>
#include <cstdio>
int main() {
    const char *entry[] = {"vertex","sensor","receiver","display"};
    for (unsigned i=0; i<4; i++) {
        ID3DBlob *code=nullptr,*errors=nullptr;
        HRESULT hr=D3DCompileFromFile(L"analog.hlsl",nullptr,nullptr,entry[i],i?"ps_5_0":"vs_5_0",
              D3DCOMPILE_OPTIMIZATION_LEVEL3|D3DCOMPILE_WARNINGS_ARE_ERRORS,0,&code,&errors);
        if(errors) { fprintf(stderr,"%s\n",(char*)errors->GetBufferPointer()); errors->Release(); }
        if(FAILED(hr)) return 1;
        printf("static const unsigned char fx_%s[] = {\n",entry[i]);
        for(size_t j=0;j<code->GetBufferSize();j++)
            printf("%u,%s",((unsigned char*)code->GetBufferPointer())[j],j%32==31?"\n":"");
        printf("};\n");
        code->Release();
    }
}
