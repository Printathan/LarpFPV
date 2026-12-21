// Headless Vulkan test. Uses the same public entry points as the Linux mod,
// with synthetic images and a private command buffer. No game files needed.
#define _POSIX_C_SOURCE 200809L
#include <vulkan/vulkan_core.h>
#include <pengvin_mod.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <stdarg.h>
#include <string.h>
#include <time.h>
#include "../analog.h"

extern AnalogPublish analog_start_v2(void (*log)(const char *, ...), int mode);
extern void analog_frame_v1(uintptr_t user, const pengvin_pre_upscale_frame_t *frame);

#define TEST(expr) do { if (!(expr)) { fprintf(stderr, "FAIL line %d: %s\n", __LINE__, #expr); exit(1); } } while (0)
#define VK(expr) TEST((expr) == VK_SUCCESS)
static void report(const char *fmt, ...) {
    va_list args;
    va_start(args, fmt);
    vprintf(fmt, args);
    va_end(args);
    putchar('\n');
    fflush(stdout);
}

static VkPhysicalDevice physical;
static VkDevice device;
static VkQueue queue;
static VkCommandBuffer cmd;
static VkImage image;
static VkBuffer staging;
static uint32_t *pixels;
static VkFormat format;
static unsigned w, h;
static AnalogPublish publish;
static pengvin_pre_upscale_frame_t frame;

static pengvin_vk_proc_fn getProc(uintptr_t d, const char *name) {
    return vkGetDeviceProcAddr((VkDevice)d, name);
}

static VkDeviceMemory memory(VkMemoryRequirements req, VkMemoryPropertyFlags flags) {
    VkPhysicalDeviceMemoryProperties props;
    vkGetPhysicalDeviceMemoryProperties(physical, &props);
    for (unsigned i = 0; i < props.memoryTypeCount; ++i) {
        if ((req.memoryTypeBits & (1u << i)) && (props.memoryTypes[i].propertyFlags & flags) == flags) {
            VkMemoryAllocateInfo info = {
                .sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
                .allocationSize = req.size, .memoryTypeIndex = i
            };
            VkDeviceMemory allocation;
            VK(vkAllocateMemory(device, &info, NULL, &allocation));
            return allocation;
        }
    }
    TEST(0);
    return VK_NULL_HANDLE;
}

static void syncImage(VkImageLayout old) {
    VkImageMemoryBarrier b = {
        .sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
        .srcAccessMask = old == VK_IMAGE_LAYOUT_UNDEFINED ? 0 : VK_ACCESS_MEMORY_WRITE_BIT,
        .dstAccessMask = VK_ACCESS_MEMORY_READ_BIT | VK_ACCESS_MEMORY_WRITE_BIT,
        .oldLayout = old, .newLayout = VK_IMAGE_LAYOUT_GENERAL,
        .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED, .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
        .image = image, .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}
    };
    vkCmdPipelineBarrier(cmd, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT,
                         0, 0, NULL, 0, NULL, 1, &b);
}

// These input levels are exactly representable normal half-floats.
static uint32_t halfBits(float value) {
    uint32_t bits;
    memcpy(&bits, &value, sizeof(bits));
    return (bits >> 13) - (112u << 10);
}

static void fill(void) {
    for (unsigned y = 0; y < h; ++y) {
        for (unsigned x = 0; x < w; ++x) {
            unsigned i = y*w+x;
            float r = x < w/2 ? .25f : 1.f, g = r, b = r;
            if (y > h/3 && y < h/2) {
                r = x < w/2 ? 1.f : .0625f;
                g = x < w/2 ? .0625f : .390625f;
                b = .0625f;
            }
            if (y > 3*h/4) r = g = b = 4.f;
            if (format == VK_FORMAT_R16G16B16A16_SFLOAT) {
                pixels[2*i] = halfBits(r) | (halfBits(g) << 16);
                pixels[2*i+1] = halfBits(b) | (halfBits(.5f) << 16);
            } else if (format == VK_FORMAT_B10G11R11_UFLOAT_PACK32) {
                pixels[i] = (halfBits(r) >> 4) | ((halfBits(g) >> 4) << 11) | ((halfBits(b) >> 5) << 22);
            } else if (format == VK_FORMAT_E5B9G9R9_UFLOAT_PACK32) {
                unsigned exp = b > 1 ? 18 : 16;
                float factor = b > 1 ? 64.f : 256.f;
                pixels[i] = (unsigned)(r*factor) | ((unsigned)(g*factor) << 9)
                          | ((unsigned)(b*factor) << 18) | (exp << 27);
            } else pixels[i] = i * 1234567u;
        }
    }
}

static float red(unsigned x, unsigned y) {
    unsigned i = y*w+x, p = pixels[i];
    if (format == VK_FORMAT_E5B9G9R9_UFLOAT_PACK32)
        return ldexpf((float)(p & 511), (int)(p >> 27) - 24);
    unsigned v;
    if (format == VK_FORMAT_B10G11R11_UFLOAT_PACK32) v = (p & 2047) << 4;
    else {
        TEST(pixels[2*i+1] >> 16 == halfBits(.5f));
        v = pixels[2*i] & 65535;
    }
    unsigned e = v >> 10;
    TEST(e < 31);
    return ldexpf((float)((v & 1023) + (e ? 1024 : 0)), e ? (int)e-25 : -24);
}

static void render(const AnalogFeed *a, unsigned attempts, bool stale) {
    fill();
    VkCommandBufferBeginInfo begin = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
    VK(vkResetCommandBuffer(cmd, 0));
    VK(vkBeginCommandBuffer(cmd, &begin));
    syncImage(VK_IMAGE_LAYOUT_UNDEFINED);
    VkBufferImageCopy copy = {
        .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {w, h, 1}
    };
    vkCmdCopyBufferToImage(cmd, staging, image, VK_IMAGE_LAYOUT_GENERAL, 1, &copy);
    syncImage(VK_IMAGE_LAYOUT_GENERAL);
    for (unsigned i = 0; i < attempts; ++i) {
        publish(a);
        if (stale) {
            struct timespec delay = {0, 170000000};
            nanosleep(&delay, NULL);
        }
        analog_frame_v1(0, &frame);
    }
    syncImage(VK_IMAGE_LAYOUT_GENERAL);
    vkCmdCopyImageToBuffer(cmd, image, VK_IMAGE_LAYOUT_GENERAL, staging, 1, &copy);
    VkMemoryBarrier read = {
        .sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER,
        .srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT, .dstAccessMask = VK_ACCESS_HOST_READ_BIT
    };
    vkCmdPipelineBarrier(cmd, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_HOST_BIT,
                         0, 1, &read, 0, NULL, 0, NULL);
    VK(vkEndCommandBuffer(cmd));
    VkSubmitInfo submission = {
        .sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cmd
    };
    VK(vkQueueSubmit(queue, 1, &submission, VK_NULL_HANDLE));
    VK(vkQueueWaitIdle(queue));
}

static void inspect(bool wide, bool pal, bool quick) {
    unsigned mid = w/2, y = h/5, color = 5*h/12;
    AnalogFeed base = {.height = pal ? 576 : 480, .field = 15, .wide = wide, .luma = 205, .chroma = 52, .sharp = .55f};
    if (format == VK_FORMAT_R8G8B8A8_UNORM) {
        render(&base, 1, false);
        for (unsigned i = 0; i < w*h; ++i) TEST(pixels[i] == i * 1234567u);
        // Retire resources on a final inactive callback while the device is live.
        publish(NULL);
        struct timespec idle = {2, 50000000};
        nanosleep(&idle, NULL);
        render(NULL, 1, false);
        return;
    }
    render(NULL, 1, false);
    TEST(red(mid-1, y) == .25f && red(mid, y) == 1.f);
    render(&base, 1, true);
    TEST(red(mid-1, y) == .25f && red(mid, y) == 1.f);

    float baseline = 0;
    for (unsigned k = 0; k < (quick ? 1u : 7u); ++k) {
        AnalogFeed a = base;
        if (k == 1 || k == 2) {
            a.link.count = pal ? 313 : 263;
            if (k == 2) a.link.roll = .35f;
            for (unsigned i = 0; i < a.link.count; ++i) {
                unsigned char *row = a.link.lines+8*i;
                row[2] = row[3] = k == 2 ? 0 : 255;
                row[4] = k == 1 ? 192 : 128;
                row[6] = row[7] = 128;
            }
        } else if (k == 4) a.link.loss = .47f;
        else if (k == 5) a.link.loss = 1.f;
        render(&a, 1, false);
        report("format %u stage %u, bar %.3f left %.3f edge %.3f/%.3f right %.3f HDR %.3f",
               format, k, red(0,y), red(mid-80,y), red(mid-1,y), red(mid,y), red(mid+80,y), red(mid,7*h/8));
        if (!wide) TEST(red(0,y) == 0.f);
        if (k == 1) {
            TEST(red(mid+60,y) < .33f && red(mid+w/5,y) > .9f);
        } else if (k == 2 || k == 5) {
            double mean = 0, sq = 0;
            for (unsigned i = mid-300; i < mid+300; ++i) {
                double p = red(i,y);
                mean += p/600.;
                sq += p*p/600.;
            }
            TEST(sq-mean*mean > .002 && mean > .035 && mean < .4);
        } else if (k == 4) {
            double err = 0;
            for (unsigned i = mid-300; i < mid-60; ++i) err += fabs(red(i,y)-.25)/240.;
            TEST(err > .008);
        } else {
            if (!k) baseline = red(mid,y);
            else TEST(red(mid,y) == baseline);
            TEST(fabs(red(mid-80,y)-.25f) < .04f && fabs(red(mid+80,y)-1.f) < .08f);
            TEST(red(mid-1,y) > .29f && red(mid,y) < .94f);
            TEST(red(mid+2,color) - red(mid+80,color) > .09f);
            TEST(red(mid,7*h/8) > 3.f && red(mid,7*h/8) < 5.f);
        }
    }
    if (!quick && wide) {
        // Four recordings in flight and a fifth that must bypass.
        render(&base, 5, false);
        render(&base, 1, false);
        TEST(red(mid,y) == baseline);
    }
    render(NULL, 1, false);
    TEST(red(mid-1,y) == .25f && red(mid,y) == 1.f);
}

static void run(VkFormat f, unsigned width, unsigned height, bool wide, bool pal, bool quick) {
    w = width; h = height; format = f;
    VkImageCreateInfo img = {
        .sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, .imageType = VK_IMAGE_TYPE_2D,
        .format = format, .extent = {w,h,1}, .mipLevels = 1, .arrayLayers = 1,
        .samples = VK_SAMPLE_COUNT_1_BIT,
        .usage = VK_IMAGE_USAGE_TRANSFER_SRC_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT
    };
    VK(vkCreateImage(device, &img, NULL, &image));
    VkMemoryRequirements req;
    vkGetImageMemoryRequirements(device, image, &req);
    VkDeviceMemory storage = memory(req, VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT);
    VK(vkBindImageMemory(device, image, storage, 0));
    VkBufferCreateInfo buf = {
        .sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = w*h*8,
        .usage = VK_BUFFER_USAGE_TRANSFER_DST_BIT | VK_BUFFER_USAGE_TRANSFER_SRC_BIT
    };
    VK(vkCreateBuffer(device, &buf, NULL, &staging));
    vkGetBufferMemoryRequirements(device, staging, &req);
    VkDeviceMemory mapped = memory(req, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);
    VK(vkBindBufferMemory(device, staging, mapped, 0));
    void *data;
    VK(vkMapMemory(device, mapped, 0, VK_WHOLE_SIZE, 0, &data));
    pixels = data;
    frame = (pengvin_pre_upscale_frame_t){
        .size = sizeof(frame), .physical_device = (uintptr_t)physical, .device = (uintptr_t)device,
        .cmd = (uintptr_t)cmd, .get_device_proc_addr = getProc, .color_image = (uint64_t)image,
        .color_width = w, .color_height = h
    };
    inspect(wide, pal, quick);
    vkUnmapMemory(device, mapped);
    vkDestroyBuffer(device, staging, NULL);
    vkDestroyImage(device, image, NULL);
    vkFreeMemory(device, mapped, NULL);
    vkFreeMemory(device, storage, NULL);
}

int main(void) {
    VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_1};
    VkInstanceCreateInfo info = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app};
    VkInstance instance;
    VK(vkCreateInstance(&info, NULL, &instance));
    unsigned count = 1;
    VkResult devices = vkEnumeratePhysicalDevices(instance, &count, &physical);
    TEST(count && (devices == VK_SUCCESS || devices == VK_INCOMPLETE));
    VkPhysicalDeviceProperties props;
    vkGetPhysicalDeviceProperties(physical, &props);
    report("Vulkan device %s", props.deviceName);
    VkQueueFamilyProperties families[32];
    count = 32;
    vkGetPhysicalDeviceQueueFamilyProperties(physical, &count, families);
    unsigned index = 0;
    while (index < count && !(families[index].queueFlags & VK_QUEUE_COMPUTE_BIT)) ++index;
    TEST(index < count);
    float priority = 1.f;
    VkDeviceQueueCreateInfo q = {
        .sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
        .queueFamilyIndex = index, .queueCount = 1, .pQueuePriorities = &priority
    };
    VkDeviceCreateInfo d = {
        .sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .queueCreateInfoCount = 1, .pQueueCreateInfos = &q
    };
    VK(vkCreateDevice(physical, &d, NULL, &device));
    vkGetDeviceQueue(device, index, 0, &queue);
    VkCommandPoolCreateInfo cp = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, .queueFamilyIndex = index,
        .flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT
    };
    VkCommandPool pool;
    VK(vkCreateCommandPool(device, &cp, NULL, &pool));
    VkCommandBufferAllocateInfo cb = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool, .commandBufferCount = 1
    };
    VK(vkAllocateCommandBuffers(device, &cb, &cmd));
    TEST(!analog_start_v2(report, 0));
    publish = analog_start_v2(report, 2);
    TEST(publish && !analog_start_v2(report, 2));
    analog_frame_v1(0, NULL);
    analog_frame_v1(0, &frame);
    bool quick = getenv("ANALOG_QUICK") != NULL;
    run(VK_FORMAT_R16G16B16A16_SFLOAT, 1280, 720, true, false, quick);
    run(VK_FORMAT_B10G11R11_UFLOAT_PACK32, 1920, 1080, false, true, quick);
    run(VK_FORMAT_E5B9G9R9_UFLOAT_PACK32, 1285, 721, true, true, quick);
    run(VK_FORMAT_R8G8B8A8_UNORM, 512, 288, true, false, quick);

    vkDestroyCommandPool(device, pool, NULL);
    vkDestroyDevice(device, NULL);
    vkDestroyInstance(instance, NULL);
    report("PASS");
    return 0;
}
