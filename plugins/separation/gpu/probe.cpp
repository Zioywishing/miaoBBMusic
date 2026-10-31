#include <chrono>
#include <fstream>
#include <iostream>
#include <vector>
extern "C" void* miaobb_gpu_create(const char*,int,int,char*,size_t);
extern "C" int miaobb_gpu_run(void*,const float*,size_t,float*,char*,size_t);
extern "C" void miaobb_gpu_destroy(void*);
int main(int argc,char** argv){
 if(argc<2)return 2;char error[4096]={};auto t=std::chrono::steady_clock::now();
 auto handle=miaobb_gpu_create(argv[1],2048,256,error,sizeof(error));
 std::cerr<<"PREPARED "<<std::chrono::duration<double>(std::chrono::steady_clock::now()-t).count()<<" "<<error<<"\n";if(!handle)return 3;
 std::vector<float> in(4*2048*256),out(in.size());
 if(argc>2){std::ifstream f(argv[2],std::ios::binary);f.read((char*)in.data(),in.size()*4);if(f.gcount()!=in.size()*4)return 4;}
 for(int r=0;r<5;r++){t=std::chrono::steady_clock::now();auto code=miaobb_gpu_run(handle,in.data(),in.size(),out.data(),error,sizeof(error));
 std::cout<<"{\"run\":"<<r<<",\"code\":"<<code<<",\"seconds\":"<<std::chrono::duration<double>(std::chrono::steady_clock::now()-t).count()<<"}"<<std::endl;
 if(code){std::cerr<<error;return 5;}}
 if(argc>3){std::ofstream f(argv[3],std::ios::binary);f.write((char*)out.data(),out.size()*4);}
 miaobb_gpu_destroy(handle);return 0;
}
