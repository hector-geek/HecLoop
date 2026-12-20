// Layout of a Microsoft ABI type descriptor used for static Rust exception objects.
class type_info {
public:
    virtual ~type_info() noexcept = default;
    void *cache;
    char decorated_name[1];
};
extern "C" void free(void *);
void operator delete(void *p) noexcept { free(p); }
extern "C" const type_info* descriptor() {
    static const type_info info{};
    return &info;
}
