// PengVIn pre-upscale compute receiver. The host owns the image, command
// buffer and submission. This module only records work during its callback.
#define _POSIX_C_SOURCE 200809L
#include <stdbool.h>
#include <stdint.h>
#include <stdatomic.h>
#include <time.h>
#include <math.h>
#include <string.h>
#include <vulkan/vulkan_core.h>
#include <pengvin_mod.h>
#include "../analog.h"
#include "pass0.h"
#include "pass1.h"
#include "pass2.h"

#define EXPORT __attribute__((visibility("default")))
typedef void (*Log)(const char *, ...);
static Log trace;
static atomic_int mode;
static atomic_flag feedLock = ATOMIC_FLAG_INIT;
static atomic_flag renderLock = ATOMIC_FLAG_INIT;
static atomic_bool active;
static atomic_uint_fast64_t lastDraw;
static AnalogFeed feed;
static uint64_t updated;
_Static_assert(sizeof(AnalogSignal) == 2592, "Signal layout must match analog.hlsl");
_Static_assert(sizeof(AnalogFeed) == 2616, "analog_start_v2 ABI");

static uint64_t millis(void) {
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (uint64_t)now.tv_sec * 1000 + now.tv_nsec / 1000000;
}

// Only the short field copy is shared with the simulation. Keep the host's
// overlay fallback active until the GPU has received a recent field.
static int publish(const AnalogFeed *value) {
    if (!value) {
        atomic_store(&active, false);
        return 0;
    }
    uint64_t now = millis(), last = atomic_load(&lastDraw);
    if (!atomic_flag_test_and_set(&feedLock)) {
        feed = *value;
        updated = now;
        atomic_store(&active, true);
        atomic_flag_clear(&feedLock);
    }
    return last && now - last < 250;
}

static bool snapshot(AnalogFeed *out) {
    if (!atomic_load(&active) || atomic_flag_test_and_set(&feedLock)) return false;
    *out = feed;
    bool fresh = millis() - updated < 150;
    atomic_flag_clear(&feedLock);
    return fresh && (out->height == 480 || out->height == 576)
        && out->link.count <= sizeof(out->link.lines)/8
        && out->luma > 0 && out->chroma > 0;
}

// Load device entry points through PengVIn's dispatch function. Only the
// physical device queries use libvulkan's instance dispatch.
#define DEVICE_FUNCTIONS(X) \
    X(CreateDescriptorSetLayout) X(DestroyDescriptorSetLayout) \
    X(CreatePipelineLayout) X(DestroyPipelineLayout) \
    X(CreateShaderModule) X(DestroyShaderModule) \
    X(CreateComputePipelines) X(DestroyPipeline) \
    X(CreateBuffer) X(DestroyBuffer) X(GetBufferMemoryRequirements) \
    X(AllocateMemory) X(FreeMemory) X(BindBufferMemory) \
    X(CreateDescriptorPool) X(DestroyDescriptorPool) \
    X(AllocateDescriptorSets) X(UpdateDescriptorSets) \
    X(CreateEvent) X(DestroyEvent) X(GetEventStatus) X(ResetEvent) \
    X(CmdUpdateBuffer) X(CmdCopyImageToBuffer) X(CmdCopyBufferToImage) \
    X(CmdClearColorImage) X(CmdPipelineBarrier) X(CmdSetEvent) \
    X(CmdBindPipeline) X(CmdBindDescriptorSets) X(CmdDispatch)
static struct {
#define DECLARE(name) PFN_vk##name name;
    DEVICE_FUNCTIONS(DECLARE)
#undef DECLARE
} vk;

enum { SLOTS = 4, FAMILIES = 32, BINDINGS = 6 };
typedef struct {
    VkBuffer buffer;
    VkDeviceMemory memory;
    VkDescriptorPool pool;
    VkDescriptorSet set;
    VkEvent done;
    VkDeviceSize capacity;
    bool pending;
} Slot;
static struct {
    VkDevice device;
    VkPhysicalDeviceMemoryProperties memory;
    uint32_t families[FAMILIES], familyCount, maxStorage;
    VkDescriptorSetLayout bindings;
    VkPipelineLayout layout;
    VkPipeline pass[3];
    Slot slots[SLOTS];
    uint64_t recorded, skipped;
    bool broken;
} gpu;

// Vulkan guarantees uniform and storage buffer offset alignments <= 256.
// Size the reusable SD buffers once for PAL. NTSC simply uses fewer rows.
enum {
    LINK = 256, SURFACE = 3072, SENSOR = 3328,
    SD_BYTES = 720 * 576 * 8,
    RECEIVER = SENSOR + SD_BYTES, SCENE = RECEIVER + SD_BYTES
};
static VkDescriptorType type(unsigned binding) {
    return binding < 3 ? VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER : VK_DESCRIPTOR_TYPE_STORAGE_BUFFER;
}
static bool check(VkResult result, int line) {
    if (result == VK_SUCCESS) return true;
    trace("analog: Vulkan step %d failed (%d), bypass", line, (int)result);
    return false;
}
#define CHECK(call) do { if (!check((call), __LINE__)) return false; } while (0)

static bool pipeline(unsigned pass, const uint32_t *code, size_t length) {
    VkShaderModuleCreateInfo sm = {
        .sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO,
        .codeSize = length, .pCode = code
    };
    VkShaderModule module;
    CHECK(vk.CreateShaderModule(gpu.device, &sm, NULL, &module));
    VkComputePipelineCreateInfo info = {
        .sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
        .stage = {
            .sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
            .stage = VK_SHADER_STAGE_COMPUTE_BIT, .module = module, .pName = "main"
        },
        .layout = gpu.layout
    };
    VkResult result = vk.CreateComputePipelines(gpu.device, VK_NULL_HANDLE, 1, &info, NULL, &gpu.pass[pass]);
    vk.DestroyShaderModule(gpu.device, module, NULL);
    return check(result, __LINE__);
}

static bool init(const pengvin_pre_upscale_frame_t *f) {
#define LOAD(name) \
    vk.name = (PFN_vk##name)f->get_device_proc_addr(f->device, "vk" #name); \
    if (!vk.name) { trace("analog: missing vk" #name ", bypass"); return false; }
    DEVICE_FUNCTIONS(LOAD)
#undef LOAD
    VkPhysicalDevice physical = (VkPhysicalDevice)f->physical_device;
    VkPhysicalDeviceProperties props;
    vkGetPhysicalDeviceProperties(physical, &props);
    vkGetPhysicalDeviceMemoryProperties(physical, &gpu.memory);
    gpu.maxStorage = props.limits.maxStorageBufferRange;

    // Upscale lists can record on a graphics or a compute queue. The hook
    // does not expose the family, so allow all compute-capable families.
    uint32_t n = 0;
    vkGetPhysicalDeviceQueueFamilyProperties(physical, &n, NULL);
    if (!n || n > FAMILIES) return false;
    VkQueueFamilyProperties family[FAMILIES];
    vkGetPhysicalDeviceQueueFamilyProperties(physical, &n, family);
    for (unsigned i = 0; i < n; ++i)
        if (family[i].queueFlags & VK_QUEUE_COMPUTE_BIT)
            gpu.families[gpu.familyCount++] = i;
    if (!gpu.familyCount) return false;

    gpu.device = (VkDevice)f->device;
    VkDescriptorSetLayoutBinding bindings[BINDINGS];
    for (unsigned i = 0; i < BINDINGS; ++i)
        bindings[i] = (VkDescriptorSetLayoutBinding){i, type(i), 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL};
    VkDescriptorSetLayoutCreateInfo set = {
        .sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO,
        .bindingCount = BINDINGS, .pBindings = bindings
    };
    CHECK(vk.CreateDescriptorSetLayout(gpu.device, &set, NULL, &gpu.bindings));
    VkPipelineLayoutCreateInfo layout = {
        .sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
        .setLayoutCount = 1, .pSetLayouts = &gpu.bindings
    };
    CHECK(vk.CreatePipelineLayout(gpu.device, &layout, NULL, &gpu.layout));
    return pipeline(0, pass0, sizeof(pass0)) && pipeline(1, pass1, sizeof(pass1))
        && pipeline(2, pass2, sizeof(pass2));
}

static void releaseSlot(Slot *s) {
    vk.DestroyEvent(gpu.device, s->done, NULL);
    vk.DestroyDescriptorPool(gpu.device, s->pool, NULL);
    vk.DestroyBuffer(gpu.device, s->buffer, NULL);
    vk.FreeMemory(gpu.device, s->memory, NULL);
    *s = (Slot){0};
}

static bool allocate(Slot *s, VkDeviceSize size) {
    VkDevice d = gpu.device;
    // Grow by whole MiB so small changes in render scale reuse the allocation.
    s->capacity = (size + 1048575) & ~UINT64_C(1048575);
    if (s->capacity > gpu.maxStorage) s->capacity = size;
    VkBufferCreateInfo info = {
        .sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
        .size = SCENE + s->capacity,
        .usage = VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT |
                 VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT | VK_BUFFER_USAGE_STORAGE_BUFFER_BIT,
        .sharingMode = gpu.familyCount > 1 ? VK_SHARING_MODE_CONCURRENT : VK_SHARING_MODE_EXCLUSIVE,
        .queueFamilyIndexCount = gpu.familyCount, .pQueueFamilyIndices = gpu.families
    };
    CHECK(vk.CreateBuffer(d, &info, NULL, &s->buffer));
    VkMemoryRequirements req;
    vk.GetBufferMemoryRequirements(d, s->buffer, &req);
    uint32_t index = 0;
    for (; index < gpu.memory.memoryTypeCount; ++index) {
        VkMemoryPropertyFlags flags = gpu.memory.memoryTypes[index].propertyFlags;
        if ((req.memoryTypeBits & (1u << index)) && (flags & VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT)
            && !(flags & (VK_MEMORY_PROPERTY_LAZILY_ALLOCATED_BIT | VK_MEMORY_PROPERTY_PROTECTED_BIT)))
            break;
    }
    if (index == gpu.memory.memoryTypeCount) return false;
    VkMemoryAllocateInfo alloc = {
        .sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = req.size, .memoryTypeIndex = index
    };
    CHECK(vk.AllocateMemory(d, &alloc, NULL, &s->memory));
    CHECK(vk.BindBufferMemory(d, s->buffer, s->memory, 0));

    VkDescriptorPoolSize sizes[] = {
        {VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER, 3}, {VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 3}
    };
    VkDescriptorPoolCreateInfo pool = {
        .sType = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, .maxSets = 1,
        .poolSizeCount = 2, .pPoolSizes = sizes
    };
    CHECK(vk.CreateDescriptorPool(d, &pool, NULL, &s->pool));
    VkDescriptorSetAllocateInfo sets = {
        .sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, .descriptorPool = s->pool,
        .descriptorSetCount = 1, .pSetLayouts = &gpu.bindings
    };
    CHECK(vk.AllocateDescriptorSets(d, &sets, &s->set));
    VkDescriptorBufferInfo buffers[BINDINGS] = {
        {s->buffer, 0, 32}, {s->buffer, LINK, sizeof(AnalogSignal)}, {s->buffer, SURFACE, 16},
        {s->buffer, SCENE, s->capacity}, {s->buffer, SENSOR, SD_BYTES}, {s->buffer, RECEIVER, SD_BYTES}
    };
    VkWriteDescriptorSet writes[BINDINGS];
    for (unsigned i = 0; i < BINDINGS; ++i) {
        writes[i] = (VkWriteDescriptorSet){
            .sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
            .dstSet = s->set, .dstBinding = i, .descriptorCount = 1,
            .descriptorType = type(i), .pBufferInfo = &buffers[i]
        };
    }
    vk.UpdateDescriptorSets(d, BINDINGS, writes, 0, NULL);
    VkEventCreateInfo done = {.sType = VK_STRUCTURE_TYPE_EVENT_CREATE_INFO};
    CHECK(vk.CreateEvent(d, &done, NULL, &s->done));
    return true;
}

static bool ready(Slot *s) {
    if (!s->pending) return true;
    VkResult status = vk.GetEventStatus(gpu.device, s->done);
    if (status == VK_EVENT_RESET) return false;
    if (status != VK_EVENT_SET || !check(vk.ResetEvent(gpu.device, s->done), __LINE__)) {
        gpu.broken = true;
        return false;
    }
    s->pending = false;
    return true;
}

// Shutdown may run after the VkDevice is gone. Retire private allocations
// while the device is known to be live and only after the last GPU access.
static void retire(void) {
    for (unsigned i = 0; i < SLOTS; ++i)
        if (!ready(&gpu.slots[i])) return;
    for (unsigned i = 0; i < SLOTS; ++i) releaseSlot(&gpu.slots[i]);
    for (unsigned i = 0; i < 3; ++i) vk.DestroyPipeline(gpu.device, gpu.pass[i], NULL);
    vk.DestroyPipelineLayout(gpu.device, gpu.layout, NULL);
    vk.DestroyDescriptorSetLayout(gpu.device, gpu.bindings, NULL);
    bool broken = gpu.broken;
    memset(&gpu, 0, sizeof(gpu));
    gpu.broken = broken;
}

static Slot *acquire(VkDeviceSize bytes) {
    if (bytes > gpu.maxStorage) return NULL;
    for (unsigned i = 0; i < SLOTS; ++i) {
        Slot *s = &gpu.slots[i];
        if (!ready(s)) {
            if (gpu.broken) break;
            continue;
        }
        if (s->capacity < bytes) {
            if (s->buffer) releaseSlot(s);
            if (!allocate(s, bytes)) {
                releaseSlot(s);
                gpu.broken = true;
                break;
            }
        }
        return s;
    }
    return NULL;
}

static void barrier(VkCommandBuffer cmd, VkPipelineStageFlags srcStage, VkAccessFlags src,
                    VkPipelineStageFlags dstStage, VkAccessFlags dst) {
    VkMemoryBarrier memory = {
        .sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER, .srcAccessMask = src, .dstAccessMask = dst
    };
    vk.CmdPipelineBarrier(cmd, srcStage, dstStage, 0, 1, &memory, 0, NULL, 0, NULL);
}

static void record(const pengvin_pre_upscale_frame_t *f, const AnalogFeed *v, Slot *s) {
    VkCommandBuffer cmd = (VkCommandBuffer)f->cmd;
    VkImage image = (VkImage)f->color_image;
    uint32_t size[] = {f->color_width, f->color_height};
    float width = v->wide ? 1.f : fminf(1.f, 4.f*size[1]/(3.f*size[0]));
    float params[] = {width, (float)v->height, v->luma, v->chroma, v->sharp,
                      (float)(v->field % 4096), 1.f, 1.f};
    const VkPipelineStageFlags all = VK_PIPELINE_STAGE_ALL_COMMANDS_BIT;
    const VkPipelineStageFlags transfer = VK_PIPELINE_STAGE_TRANSFER_BIT;
    const VkPipelineStageFlags compute = VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT;
    const VkAccessFlags read = VK_ACCESS_TRANSFER_READ_BIT, write = VK_ACCESS_TRANSFER_WRITE_BIT;
    const VkAccessFlags load = VK_ACCESS_SHADER_READ_BIT, store = VK_ACCESS_SHADER_WRITE_BIT;
    barrier(cmd, all, VK_ACCESS_MEMORY_WRITE_BIT, transfer, read | write);
    vk.CmdUpdateBuffer(cmd, s->buffer, 0, sizeof(params), params);
    vk.CmdUpdateBuffer(cmd, s->buffer, LINK, sizeof(v->link), &v->link);
    vk.CmdUpdateBuffer(cmd, s->buffer, SURFACE, sizeof(size), size);

    // ABI 1.4 exposes no VkFormat. PengVIn's external upscaler accepts
    // RGBA16F, R11G11B10 or RGB9E5 in GENERAL with both transfer usages.
    // Save the full raw image first, then ask the GPU how it encodes white.
    // The last copy restores all the original bytes on an unknown tag.
    // Everything below is recorded together, without a fallible allocation,
    // host readback, borrowed image view or extra queue submission.
    VkBufferImageCopy full = {
        .bufferOffset = SCENE, .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1},
        .imageExtent = {size[0], size[1], 1}
    };
    VkBufferImageCopy probe = {
        .bufferOffset = SURFACE + 8, .imageSubresource = full.imageSubresource, .imageExtent = {1, 1, 1}
    };
    VkImageSubresourceRange range = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1};
    VkClearColorValue white = {.float32 = {1.f, 1.f, 1.f, 1.f}};
    vk.CmdCopyImageToBuffer(cmd, image, VK_IMAGE_LAYOUT_GENERAL, s->buffer, 1, &full);
    barrier(cmd, transfer, read, transfer, write);
    vk.CmdClearColorImage(cmd, image, VK_IMAGE_LAYOUT_GENERAL, &white, 1, &range);
    barrier(cmd, transfer, write, transfer, read);
    vk.CmdCopyImageToBuffer(cmd, image, VK_IMAGE_LAYOUT_GENERAL, s->buffer, 1, &probe);
    barrier(cmd, transfer, write, compute, VK_ACCESS_UNIFORM_READ_BIT | load | store);

    vk.CmdBindDescriptorSets(cmd, VK_PIPELINE_BIND_POINT_COMPUTE, gpu.layout, 0, 1, &s->set, 0, NULL);
    for (unsigned i = 0; i < 3; ++i) {
        unsigned w = i == 2 ? size[0] : 720, h = i == 2 ? size[1] : v->height;
        vk.CmdBindPipeline(cmd, VK_PIPELINE_BIND_POINT_COMPUTE, gpu.pass[i]);
        vk.CmdDispatch(cmd, (w+7)/8, (h+7)/8, 1);
        if (i < 2) barrier(cmd, compute, store, compute, load | store);
    }
    barrier(cmd, compute | transfer, store | write, transfer, read | write);
    vk.CmdCopyBufferToImage(cmd, s->buffer, image, VK_IMAGE_LAYOUT_GENERAL, 1, &full);
    barrier(cmd, transfer, write, all, VK_ACCESS_MEMORY_READ_BIT | VK_ACCESS_MEMORY_WRITE_BIT);
    vk.CmdSetEvent(cmd, s->done, all);
    s->pending = true;
    atomic_store(&lastDraw, millis());
    if (++gpu.recorded == 1 || gpu.recorded % 600 == 0)
        trace("analog: Vulkan recorded=%llu busy=%llu %ux%u -> 720x%u active=%.3f luma=%.1f chroma=%.1f",
              (unsigned long long)gpu.recorded, (unsigned long long)gpu.skipped,
              size[0], size[1], v->height, width, v->luma, v->chroma);
}

EXPORT AnalogPublish analog_start_v2(Log log, int requested) {
    if (!log || requested < 1 || requested > 2 || atomic_flag_test_and_set(&renderLock)) return NULL;
    if (atomic_load(&mode)) {
        atomic_flag_clear(&renderLock);
        return NULL;
    }
    trace = log;
    atomic_store(&mode, requested);
    trace("analog: watching for PengVIn pre-upscale frames, mode=%d", requested);
    atomic_flag_clear(&renderLock);
    return publish;
}

EXPORT void analog_frame_v1(uintptr_t user, const pengvin_pre_upscale_frame_t *f) {
    (void)user;
    int setting = atomic_load(&mode);
    if (!setting || !f || f->size < sizeof(*f) || !f->get_device_proc_addr ||
        !f->device || !f->physical_device || !f->cmd || !f->color_image ||
        !f->color_width || !f->color_height || f->color_width > 16384 || f->color_height > 16384 ||
        atomic_flag_test_and_set(&renderLock)) return;
    static bool observed;
    if (!observed) {
        observed = true;
        trace("analog: PengVIn pre-upscale observed %ux%u", f->color_width, f->color_height);
    }
    AnalogFeed v;
    if (setting == 2 && !gpu.broken && snapshot(&v)) {
        if (!gpu.device && !init(f)) gpu.broken = true;
        if (!gpu.broken && gpu.device == (VkDevice)f->device) {
            Slot *s = acquire((VkDeviceSize)f->color_width * f->color_height * 8);
            if (s) record(f, &v, s);
            else if (++gpu.skipped == 1) trace("analog: Vulkan receiver busy or unavailable, bypass");
        }
    } else if (gpu.device == (VkDevice)f->device && millis() - atomic_load(&lastDraw) > 2000) {
        retire();
    }
    atomic_flag_clear(&renderLock);
}
