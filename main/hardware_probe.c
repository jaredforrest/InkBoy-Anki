#include <errno.h>
#include "hardware_probe.h"
#include "game_session.h"
#include "game_storage.h"
#include "display_config.h"
#include "screen.h"
#include "screen_draw.h"
#include "anki_wifi.h"
#include "clock.h"
#include "driver/usb_serial_jtag.h"
#include "esp_heap_caps.h"
#include "esp_log.h"
#include "esp_timer.h"
#include "esp_netif_sntp.h"
#include "esp_random.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "card_layout.h"
#include "study_session.h"
#include "sync_client.h"
#include "esp_transport.h"
#include "esp_crt_bundle.h"
#include <sys/stat.h>
#include <sys/time.h>
#include <unistd.h>
#include <string.h>
#include <stdio.h>
#include <stdlib.h>

#define TEST_ROOT "/sdcard/inkboy-test"
#define PROD_ROOT "/sdcard/inkboy"
static const char *TAG = "physical-test";
extern const uint8_t rom_start[] asm("_binary_big2small_gb_start");
extern const uint8_t rom_end[] asm("_binary_big2small_gb_end");

static void memory(const char *phase)
{
    ESP_LOGI(TAG,"MEM %s internal=%u largest=%u min=%u psram=%u largest_psram=%u min_psram=%u stack=%u", phase,
        (unsigned)heap_caps_get_free_size(MALLOC_CAP_INTERNAL|MALLOC_CAP_8BIT),
        (unsigned)heap_caps_get_largest_free_block(MALLOC_CAP_INTERNAL|MALLOC_CAP_8BIT),
        (unsigned)heap_caps_get_minimum_free_size(MALLOC_CAP_INTERNAL|MALLOC_CAP_8BIT),
        (unsigned)heap_caps_get_free_size(MALLOC_CAP_SPIRAM),
        (unsigned)heap_caps_get_largest_free_block(MALLOC_CAP_SPIRAM),
        (unsigned)heap_caps_get_minimum_free_size(MALLOC_CAP_SPIRAM),
        (unsigned)uxTaskGetStackHighWaterMark(NULL));
}
static bool mount(void)
{
    if(game_storage_mount()!=ESP_OK) { ESP_LOGE(TAG,"SD_MOUNT_FAILED");return false; }
    mkdir(TEST_ROOT,0700);mkdir(TEST_ROOT "/fonts",0700);mkdir(PROD_ROOT "/fonts",0700);return true;
}
static bool allowed_path(const char *name,char *path,size_t size)
{
    if (!strcmp(name,"test.cfg")) snprintf(path,size,TEST_ROOT "/test.cfg");
    else if (!strcmp(name,"standalone.cfg")) snprintf(path,size,PROD_ROOT "/standalone.cfg");
    else {
        unsigned font;char tail;
        if(sscanf(name,"font-%u.ibf%c",&font,&tail)!=1) return false;
        const unsigned sizes[]={10,12,14,16,18,20,24,28,32,40,48,64};bool found=false;
        for(unsigned i=0;i<sizeof(sizes)/sizeof(sizes[0]);i++)if(font==sizes[i])found=true;
        if(!found)return false;
        snprintf(path,size,PROD_ROOT "/fonts/%s",name);
    }
    return true;
}
static void receive_file(const char *name,unsigned length)
{
    char path[128],temp[136];
    if(!length||length>2000000||!mount()||!allowed_path(name,path,sizeof(path))) {ESP_LOGE(TAG,"PUT_REJECTED");return;}
    snprintf(temp,sizeof(temp),"%s.tmp",path);FILE *file=fopen(temp,"wb");
    if(!file){ESP_LOGE(TAG,"PUT_OPEN_FAILED");return;}
    ESP_LOGI(TAG,"PUT_READY %u",length);
    uint8_t buffer[512];unsigned received=0;bool ok=true;
    while(received<length){
        unsigned wanted=length-received;if(wanted>sizeof(buffer))wanted=sizeof(buffer);
        int n=usb_serial_jtag_read_bytes(buffer,wanted,pdMS_TO_TICKS(5000));
        if(n<=0||fwrite(buffer,1,(size_t)n,file)!=(size_t)n){ok=false;break;}
        received+=(unsigned)n;
    }
    ok=ok&&!fflush(file)&&!fsync(fileno(file));if(fclose(file))ok=false;
    if(ok){unlink(path);ok=rename(temp,path)==0;}else unlink(temp);
    ESP_LOGI(TAG,"PUT_DONE %s %u %d",name,received,ok);
}

#ifndef INKBOY_PHYSICAL_BASELINE
typedef struct {char ssid[33],password[65],endpoint[128],key[129];} test_config_t;
static bool test_config(test_config_t *cfg,bool live)
{
    memset(cfg,0,sizeof(*cfg));FILE *f=fopen(live?PROD_ROOT "/standalone.cfg":TEST_ROOT "/test.cfg","r");if(!f)return false;
    char line[256];while(fgets(line,sizeof(line),f)){
        line[strcspn(line,"\r\n")]=0;char *val=strchr(line,'=');if(!val)continue;*val++=0;
        char *dst=NULL;size_t cap=0;
        if(!strcmp(line,"ssid")){dst=cfg->ssid;cap=sizeof(cfg->ssid);}else if(!strcmp(line,"password")){dst=cfg->password;cap=sizeof(cfg->password);}else if(!strcmp(line,"endpoint")){dst=cfg->endpoint;cap=sizeof(cfg->endpoint);}else if(!strcmp(line,"key")){dst=cfg->key;cap=sizeof(cfg->key);}
        if(dst&&strlen(val)<cap)memcpy(dst,val,strlen(val)+1);
    }fclose(f);return cfg->ssid[0]&&cfg->key[0]&&(live||!strncmp(cfg->endpoint,"http://192.168.1.",17));
}
/* Local disposable server only. This code is excluded from released firmware. */
typedef struct {const char *endpoint;esp_http_client_handle_t http;} local_transport_t;
static int open_local(void *opaque,const char *method,const char *header,const void *data,size_t len)
{
    local_transport_t *c=opaque;char url[256];snprintf(url,sizeof(url),"%s/sync/%s",c->endpoint,method);
    esp_http_client_config_t cfg={.url=url,.method=HTTP_METHOD_POST,.timeout_ms=30000,.disable_auto_redirect=true};
    c->http=esp_http_client_init(&cfg);if(!c->http)return -1;
    if(esp_http_client_set_header(c->http,"anki-sync",header)!=ESP_OK||esp_http_client_open(c->http,(int)len)!=ESP_OK)return -1;
    const char *cursor=data;while(len){int n=esp_http_client_write(c->http,cursor,(int)len);if(n<=0)return -1;cursor+=n;len-=n;}
    if(esp_http_client_fetch_headers(c->http)<0)return -1;
    return esp_http_client_get_status_code(c->http);
}
static int read_local(void *opaque,void *data,size_t len){local_transport_t *c=opaque;int n=esp_http_client_read(c->http,data,(int)len);return n==0&&!esp_http_client_is_complete_data_received(c->http)?-1:n;}
static void close_local(void *opaque){local_transport_t *c=opaque;if(c->http){esp_http_client_cleanup(c->http);c->http=NULL;}}
static void *external_alloc(size_t size){void *p=heap_caps_malloc(size,MALLOC_CAP_SPIRAM|MALLOC_CAP_8BIT);return p?p:malloc(size);}
static bool snpt(void){esp_sntp_config_t config=ESP_NETIF_SNTP_DEFAULT_CONFIG("pool.ntp.org");if(esp_netif_sntp_init(&config)!=ESP_OK)return false;bool ok=esp_netif_sntp_sync_wait(pdMS_TO_TICKS(12000))==ESP_OK;esp_netif_sntp_deinit();return ok;}
static void run_anki(void)
{
    test_config_t config;if(!mount()||!test_config(&config,false)){ESP_LOGE(TAG,"ANKI_TEST_CONFIG_FAILED");return;}
    display_config_t prior=display_config_get(),mono=prior;mono.mode=DISPLAY_DITHERED;display_config_set(&mono);
    cJSON_Hooks hooks={.malloc_fn=external_alloc,.free_fn=free};cJSON_InitHooks(&hooks);
    memory("before_wifi");int64_t start=esp_timer_get_time();
    if(!anki_wifi_start(config.ssid,config.password)){ESP_LOGE(TAG,"TEST_WIFI_FAILED");goto done;}
    ESP_LOGI(TAG,"WIFI_MS %lld",(long long)((esp_timer_get_time()-start)/1000));memory("wifi");
    if(!snpt()){ESP_LOGE(TAG,"TEST_SNTP_FAILED");goto wifi_done;}
    local_transport_t local={.endpoint=config.endpoint};char session[33];snprintf(session,sizeof(session),"test-%08lx",(unsigned long)esp_random());
    anki_sync_client_t client={.transport={&local,open_local,read_local,close_local},.key=config.key,.session=session};
    unsigned uploaded=0;start=esp_timer_get_time();
    bool ok=anki_sync_refresh(&client,TEST_ROOT "/collection.anki2",TEST_ROOT "/reviews.log",TEST_ROOT "/collection.new",TEST_ROOT "/collection.previous",&uploaded);
    ESP_LOGI(TAG,"INITIAL_SYNC %d MS %lld uploaded %u",ok,(long long)((esp_timer_get_time()-start)/1000),uploaded);memory("download");
    anki_wifi_stop();if(!ok)goto done;
    memory("offline");
    const char *decks[]={"Mandarin Bridge","Unit Conversions"};
    for(unsigned i=0;i<2;i++){
        anki_study_session_t study;anki_card_t card={0};anki_deck_config_t deck;
        start=esp_timer_get_time();int status=anki_study_open(&study,TEST_ROOT "/collection.anki2",TEST_ROOT "/reviews.log",time(NULL),0);
        if(status!=SQLITE_OK){ESP_LOGE(TAG,"STUDY_OPEN_FAILED %d",status);goto done;}
        status=anki_study_next(&study,decks[i],&card,&deck);ESP_LOGI(TAG,"NEXT_CARD %s %d MS %lld",decks[i],status,(long long)((esp_timer_get_time()-start)/1000));
        if(status!=SQLITE_OK){anki_study_close(&study);goto done;}memory("card_loaded");
        for(unsigned side=0;side<2;side++){
            unsigned pages=1;for(unsigned page=0;page<pages;page++){
                start=esp_timer_get_time();ok=inkboy_render_card(PROD_ROOT "/fonts",card.deck_name,card.fields,side,page,&pages,screen_panel());
                int64_t rendered=esp_timer_get_time();if(ok){screen_draw_anki_footer(screen_panel(),side,2,page,pages,false);ok=screen_present(true);}
                ESP_LOGI(TAG,"CARD_PAGE deck=%u side=%u page=%u ok=%d render_ms=%lld display_ms=%lld",i,side,page,ok,(long long)((rendered-start)/1000),(long long)((esp_timer_get_time()-rendered)/1000));memory("rendered");
                if(!ok)break;
                vTaskDelay(pdMS_TO_TICKS(250));
            }if(!ok)break;
        }
        struct timeval t;gettimeofday(&t,NULL);start=esp_timer_get_time();
        if(ok)ok=anki_study_grade(&study,TEST_ROOT "/reviews.log",&card,&deck,(int64_t)t.tv_sec*1000+t.tv_usec/1000,3,1200);
        ESP_LOGI(TAG,"OFFLINE_GRADE %u %d MS %lld",i,ok,(long long)((esp_timer_get_time()-start)/1000));
        anki_card_clear(&card);anki_study_close(&study);if(!ok)goto done;
    }
    if(!anki_wifi_start(config.ssid,config.password))goto done;
    start=esp_timer_get_time();snprintf(session,sizeof(session),"test-%08lx",(unsigned long)esp_random());
    ok=anki_sync_refresh(&client,TEST_ROOT "/collection.anki2",TEST_ROOT "/reviews.log",TEST_ROOT "/collection.new",TEST_ROOT "/collection.previous",&uploaded);
    ESP_LOGI(TAG,"UPLOAD_SYNC %d MS %lld uploaded %u",ok,(long long)((esp_timer_get_time()-start)/1000),uploaded);memory("upload");
wifi_done:anki_wifi_stop();
done:memory("finished");display_config_set(&prior);ESP_LOGI(TAG,"ANKI_TEST_FINISHED");
}
static void run_live(void)
{
    test_config_t config;
    if(!mount()||!test_config(&config,true)){ESP_LOGE(TAG,"LIVE_CONFIG_FAILED");return;}
    memory("before_live_tls");
    if(!anki_wifi_start(config.ssid,config.password)){ESP_LOGE(TAG,"LIVE_WIFI_FAILED");return;}
    if(!snpt()){ESP_LOGE(TAG,"LIVE_SNTP_FAILED");anki_wifi_stop();return;}
    (void)clock_set_utc(time(NULL));
    anki_esp_context_t context={.endpoint="https://sync.ankiweb.net"};char session[33];snprintf(session,sizeof(session),"test-%08lx",(unsigned long)esp_random());
    anki_sync_client_t client={.transport=anki_esp_transport(&context),.key=config.key,.session=session};
    int64_t start=esp_timer_get_time();cJSON *req=cJSON_Parse("{\"v\":11,\"cv\":\"anki,26.11 (InkBoy-dev),linux\"}");
    cJSON *meta=anki_sync_json(&client,"meta",req);cJSON_Delete(req);
    bool ok=cJSON_IsTrue(cJSON_GetObjectItemCaseSensitive(meta,"cont"));cJSON_Delete(meta);
    ESP_LOGI(TAG,"LIVE_META %d MS %lld",ok,(long long)((esp_timer_get_time()-start)/1000));memory("live_meta");
    if(ok){
        unlink(TEST_ROOT "/live.anki2");start=esp_timer_get_time();ok=anki_sync_download(&client,TEST_ROOT "/live.anki2");
        ESP_LOGI(TAG,"LIVE_DOWNLOAD %d MS %lld",ok,(long long)((esp_timer_get_time()-start)/1000));memory("live_download");
    }
    anki_wifi_stop();memory("live_offline");
    if (ok) {
        sqlite3 *db = NULL;
        ok = anki_collection_open(TEST_ROOT "/live.anki2", &db) == SQLITE_OK;
        if (ok) {
            sqlite3_stmt *stmt = NULL;
            ok = sqlite3_prepare_v2(db, "SELECT min(id) FROM cards GROUP BY did LIMIT 6", -1, &stmt, NULL) == SQLITE_OK;
            unsigned rendered = 0;
            while (ok && sqlite3_step(stmt) == SQLITE_ROW) {
                anki_card_t card = {0};
                if (anki_collection_card(db, sqlite3_column_int64(stmt, 0), &card) != SQLITE_OK) { ok = false; break; }
                for (unsigned side = 0; side < 2 && ok; side++) {
                    unsigned pages = 1, audio = 0, source = 0;
                    start = esp_timer_get_time();
                    ok = inkboy_render_card_with_media(PROD_ROOT "/fonts", card.deck_name, card.fields, card.layout, side, 0, &pages, &audio, &source, screen_panel());
                    int64_t end = esp_timer_get_time();
                    if (ok) {
                        screen_draw_anki_footer(screen_panel(), side, 2, 0, pages, false);
                        ok = screen_present(true);
                    }
                    ESP_LOGI(TAG, "LIVE_RENDER side=%u success=%d render_ms=%lld display_ms=%lld", side, ok, (long long)((end-start)/1000), (long long)((esp_timer_get_time()-end)/1000));
                    memory("live_render");
                }
                anki_card_clear(&card);
                if (ok) rendered++;
            }
            sqlite3_finalize(stmt);
            sqlite3_close(db);
            ESP_LOGI(TAG, "LIVE_RENDERED_DECKS %u", rendered);
            ok = ok && rendered > 0;
        }
    }
    ESP_LOGI(TAG,"LIVE_TEST_FINISHED %d",ok);
}
#endif
void hardware_probe_run(void)
{
    usb_serial_jtag_driver_config_t driver={.tx_buffer_size=1024,.rx_buffer_size=2048};
    esp_err_t error=usb_serial_jtag_driver_install(&driver);ESP_LOGI(TAG,"PROBE_READY %d",error);memory("home");
    char line[128];unsigned n=0;
    for(;;){char b;if(usb_serial_jtag_read_bytes(&b,1,pdMS_TO_TICKS(100))<=0)continue;
        if(b=='\n'||b=='\r'){
            line[n]=0;if(n){unsigned length;char name[64];
            if(sscanf(line,"put %63s %u",name,&length)==2)receive_file(name,length);
            else if(!strcmp(line,"bench") || !strcmp(line,"bench-dither")){
                display_config_t prior = display_config_get(), test = prior;
                if (!strcmp(line, "bench-dither")) { test.mode = DISPLAY_DITHERED; display_config_set(&test); }
                memory("before_game");
                bool ok=game_session_physical_benchmark(rom_start,(size_t)(rom_end-rom_start),17);
                ESP_LOGI(TAG,"GAME_TEST_FINISHED %d",ok);memory("after_game");display_config_set(&prior);
            }
#ifndef INKBOY_PHYSICAL_BASELINE
            else if(!strcmp(line,"anki"))run_anki();else if(!strcmp(line,"live"))run_live();
            else if(!strcmp(line,"cleanup")){
                const char *files[]={ TEST_ROOT "/test.cfg", TEST_ROOT "/test.cfg.tmp", TEST_ROOT "/collection.anki2",
                    TEST_ROOT "/collection.new", TEST_ROOT "/collection.previous", TEST_ROOT "/reviews.log", TEST_ROOT "/live.anki2" };
                bool ok=true;
                for(unsigned i=0;i<sizeof(files)/sizeof(files[0]);i++) if(unlink(files[i])&&errno!=ENOENT)ok=false;
                rmdir(TEST_ROOT "/fonts"); if(rmdir(TEST_ROOT)&&errno!=ENOENT)ok=false;
                ESP_LOGI(TAG,"CLEANUP %d",ok);
            }
#endif
            else if(!strcmp(line,"mem"))memory("manual");else if(!strcmp(line,"mount"))ESP_LOGI(TAG,"MOUNT %d",mount());}
            n=0;
        } else if(n+1<sizeof(line))line[n++]=b;else n=0;
    }
}
