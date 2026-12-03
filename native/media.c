/* Narrow, owning C ABI; Rust never mirrors FFmpeg private struct layouts. */
#include <stdint.h>
#include <stddef.h>
#include <errno.h>
#include <limits.h>
#include <string.h>
#include <libavformat/avformat.h>
#include <libavcodec/avcodec.h>
#include <libavutil/avutil.h>
#include <libavutil/mem.h>
#include <libavutil/error.h>
#include <libavutil/dict.h>
#include <libavutil/common.h>
#include <libavutil/hwcontext.h>
#include <libavutil/pixdesc.h>
#include <libswscale/swscale.h>

typedef struct {
    int64_t duration_us;
    int video, audio, width, height;
} VEInfo;
typedef struct {
    uint8_t *data;
    int width, height, stride;
    int64_t pts_us;
} VEFrame;
typedef struct {
    AVFormatContext *fmt;
    AVCodecContext *codec;
    AVPacket *packet;
    AVFrame *frame;
    AVFrame *software;
    enum AVPixelFormat hw_format;
    struct SwsContext *sws;
    int stream, draining;
} VEDecoder;

const char *ve_media_version(void) { return av_version_info(); }
void ve_media_error(int code, char *buf, size_t size) { av_strerror(code,buf,size); }
static int open_local(AVFormatContext **fmt,const char *path) {
    AVDictionary *opts=NULL;
    av_dict_set(&opts,"protocol_whitelist","file",0);
    int r=avformat_open_input(fmt,path,NULL,&opts);
    av_dict_free(&opts);
    if(r<0)return r;
    r=avformat_find_stream_info(*fmt,NULL);
    if(r<0)avformat_close_input(fmt);
    return r;
}
int ve_media_probe(const char *path,VEInfo *out) {
    AVFormatContext *fmt=NULL;
    int r=open_local(&fmt,path);
    if(r<0)return r;
    *out=(VEInfo){0};
    out->duration_us=fmt->duration==AV_NOPTS_VALUE?-1:fmt->duration;
    for(unsigned i=0;i<fmt->nb_streams;i++){
        AVStream *s=fmt->streams[i];
        AVCodecParameters *p=s->codecpar;
        if(p->codec_type==AVMEDIA_TYPE_VIDEO && !(s->disposition&AV_DISPOSITION_ATTACHED_PIC)){
            if(!out->video){out->width=p->width;out->height=p->height;} out->video=1;
        }
        if(p->codec_type==AVMEDIA_TYPE_AUDIO)out->audio=1;
    }
    avformat_close_input(&fmt);
    return 0;
}
void ve_decoder_close(VEDecoder *d){
    if(!d)return;
    sws_freeContext(d->sws);
    av_frame_free(&d->frame);
    av_frame_free(&d->software);
    av_packet_free(&d->packet);
    avcodec_free_context(&d->codec);
    avformat_close_input(&d->fmt);
    av_free(d);
}
static enum AVPixelFormat select_hw_format(AVCodecContext *ctx,const enum AVPixelFormat *formats){
    VEDecoder *d=ctx->opaque;
    for(const enum AVPixelFormat *p=formats;*p!=AV_PIX_FMT_NONE;p++)if(*p==d->hw_format)return *p;
    return AV_PIX_FMT_NONE;
}
int ve_decoder_open(const char *path,const char *hardware,VEDecoder **out){
    VEDecoder *d=av_mallocz(sizeof(*d));
    if(!d)return AVERROR(ENOMEM);
    *out=NULL;
    int r=open_local(&d->fmt,path);
    if(r<0)goto fail;
    const AVCodec *codec=NULL;
    r=av_find_best_stream(d->fmt,AVMEDIA_TYPE_VIDEO,-1,-1,&codec,0);
    if(r<0)goto fail;
    d->stream=r;
    d->codec=avcodec_alloc_context3(codec);
    d->packet=av_packet_alloc(); d->frame=av_frame_alloc(); d->software=av_frame_alloc();
    if(!d->codec||!d->packet||!d->frame||!d->software){r=AVERROR(ENOMEM);goto fail;}
    r=avcodec_parameters_to_context(d->codec,d->fmt->streams[d->stream]->codecpar);
    if(r<0)goto fail;
    d->hw_format=AV_PIX_FMT_NONE;
    if(hardware){
        enum AVHWDeviceType type=av_hwdevice_find_type_by_name(hardware);
        if(type==AV_HWDEVICE_TYPE_NONE){r=AVERROR(ENOSYS);goto fail;}
        for(int i=0;;i++){
            const AVCodecHWConfig *config=avcodec_get_hw_config(codec,i);
            if(!config)break;
            if((config->methods&AV_CODEC_HW_CONFIG_METHOD_HW_DEVICE_CTX)&&config->device_type==type){
                d->hw_format=config->pix_fmt;break;
            }
        }
        if(d->hw_format==AV_PIX_FMT_NONE){r=AVERROR(ENOSYS);goto fail;}
        r=av_hwdevice_ctx_create(&d->codec->hw_device_ctx,type,NULL,NULL,0);
        if(r<0)goto fail;
        d->codec->opaque=d;d->codec->get_format=select_hw_format;
    }
    r=avcodec_open2(d->codec,codec,NULL);
    if(r<0)goto fail;
    *out=d;return 0;
fail:
    ve_decoder_close(d);return r;
}
int ve_decoder_seek(VEDecoder *d,int64_t us){
    if(us<0)return AVERROR(EINVAL);
    AVStream *s=d->fmt->streams[d->stream];
    int64_t ts=av_rescale_q(us,AV_TIME_BASE_Q,s->time_base);
    if(s->start_time!=AV_NOPTS_VALUE)ts=av_sat_add64(ts,s->start_time);
    int r=av_seek_frame(d->fmt,d->stream,ts,AVSEEK_FLAG_BACKWARD);
    if(r<0)return r;
    avcodec_flush_buffers(d->codec);
    av_packet_unref(d->packet);av_frame_unref(d->frame);av_frame_unref(d->software);
    d->draining=0;
    return 0;
}
void ve_frame_free(VEFrame *f){av_freep(&f->data);}
int ve_decoder_next(VEDecoder *d,VEFrame *out){
    *out=(VEFrame){0};
    for(;;){
        int r=avcodec_receive_frame(d->codec,d->frame);
        if(r==AVERROR_EOF)return 0;
        if(r>=0){
            AVFrame *f=d->frame;
            if(d->hw_format!=AV_PIX_FMT_NONE){
                if(f->format!=d->hw_format)return AVERROR(EINVAL);
                av_frame_unref(d->software);
                r=av_hwframe_transfer_data(d->software,f,0);
                if(r<0)return r;
                r=av_frame_copy_props(d->software,f);
                if(r<0)return r;
                f=d->software;
            }
            int w=f->width,h=f->height;
            if(w<=0||h<=0||w>16384||h>16384)return AVERROR(EINVAL);
            int stride=w*4;
            uint8_t *data=av_malloc((size_t)stride*h+AV_INPUT_BUFFER_PADDING_SIZE);
            if(!data)return AVERROR(ENOMEM);
            d->sws=sws_getCachedContext(d->sws,w,h,f->format,w,h,AV_PIX_FMT_RGBA,SWS_BILINEAR|SWS_ACCURATE_RND|SWS_FULL_CHR_H_INT,NULL,NULL,NULL);
            if(!d->sws){av_free(data);return AVERROR(ENOMEM);}
            /* RGBA is always full range. Apply decoded YUV matrix/range
             * on each frame, since metadata can change without a size change.
             * RGB inputs already carry full-range component values. */
            const AVPixFmtDescriptor *desc=av_pix_fmt_desc_get(f->format);
            if(desc && !(desc->flags & AV_PIX_FMT_FLAG_RGB) && desc->nb_components>=3){
                enum AVColorSpace matrix=f->colorspace;
                if(matrix==AVCOL_SPC_UNSPECIFIED)matrix=d->codec->colorspace;
                int cs=SWS_CS_DEFAULT;
                switch(matrix){
                    case AVCOL_SPC_BT709:cs=SWS_CS_ITU709;break;
                    case AVCOL_SPC_BT470BG:case AVCOL_SPC_SMPTE170M:cs=SWS_CS_ITU601;break;
                    case AVCOL_SPC_FCC:cs=SWS_CS_FCC;break;
                    case AVCOL_SPC_SMPTE240M:cs=SWS_CS_SMPTE240M;break;
                    case AVCOL_SPC_BT2020_NCL:cs=SWS_CS_BT2020;break;
                    default:cs=h>=720?SWS_CS_ITU709:SWS_CS_ITU601;break;
                }
                enum AVColorRange range=f->color_range;
                if(range==AVCOL_RANGE_UNSPECIFIED)range=d->codec->color_range;
                int full=range==AVCOL_RANGE_JPEG;
                if(range==AVCOL_RANGE_UNSPECIFIED && desc->name && !strncmp(desc->name,"yuvj",4))full=1;
                const int *coeff=sws_getCoefficients(cs);
                r=sws_setColorspaceDetails(d->sws,coeff,full,coeff,1,0,1<<16,1<<16);
                if(r<0){av_free(data);return r;}
            }
            uint8_t *dst[4]={data,NULL,NULL,NULL}; int lines[4]={stride,0,0,0};
            r=sws_scale(d->sws,(const uint8_t *const*)f->data,f->linesize,0,h,dst,lines);
            if(r!=h){av_free(data);return r<0?r:AVERROR(EINVAL);}
            AVStream *s=d->fmt->streams[d->stream];
            int64_t ts=f->best_effort_timestamp;
            if(ts!=AV_NOPTS_VALUE && s->start_time!=AV_NOPTS_VALUE)ts=av_sat_sub64(ts,s->start_time);
            out->pts_us=ts==AV_NOPTS_VALUE?INT64_MIN:av_rescale_q(ts,s->time_base,AV_TIME_BASE_Q);
            out->data=data;out->width=w;out->height=h;out->stride=stride;
            av_frame_unref(d->frame);av_frame_unref(d->software);return 1;
        }
        if(r!=AVERROR(EAGAIN))return r;
        if(d->draining)return AVERROR(EINVAL);
        do{
            r=av_read_frame(d->fmt,d->packet);
            if(r<0)break;
            if(d->packet->stream_index==d->stream)break;
            av_packet_unref(d->packet);
        }while(1);
        if(r==AVERROR_EOF){
            d->draining=1;r=avcodec_send_packet(d->codec,NULL);
        }else if(r>=0){
            r=avcodec_send_packet(d->codec,d->packet);
            av_packet_unref(d->packet);
        }
        if(r<0 && r!=AVERROR_EOF)return r;
    }
}
