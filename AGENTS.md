# PoSQL · Hướng dẫn agent từ G9.2

Đọc [quy trình nhánh và review](docs/branch-review.md), [bảng điều phối](docs/status.md) và phần **Giới hạn kế hoạch và review** ở đầu kế hoạch của mốc đang làm. Kiểm tra `git status -sb` và SHA trước khi sửa. Gateway dùng Rust. C#, Node.js và Python chỉ phục vụ thử nghiệm bên ngoài dịch vụ.

## Nhánh review luôn chỉ đọc

**Hệ thống tự động của chủ dự án đã phụ trách toàn bộ việc ghi báo cáo.** Agent phát triển và tích hợp chỉ đọc `review/**` bằng Git. Không tạo, checkout để sửa, commit, push, force-push, đổi tên hay xóa nhánh review. Không ghi phản hồi, biên nhận, trạng thái hoặc tệp vào đó. Không thiết lập thêm workflow review. Nếu đang đứng trên nhánh review, không sửa tại chỗ. Kiểm tra thay đổi cục bộ và dùng nhánh nguồn phù hợp để làm việc.

## Chọn nhánh

- Cả **kế hoạch và code** đều là nhánh nguồn cần review. Giữ chữ thường. Theo [sổ nhánh G9.10](docs/status.md#đồng-bộ-review-g910), dùng `plan/g9.10` cho kế hoạch, `g910/a-tds`, `g910/b-compiler`, `g910/c-postgres`, `g910/d-integration` cho bốn luồng và `g910/integration` cho bản ghép. Giữ [các nhánh G9.9](docs/status.md#đồng-bộ-review-g99) để đối chiếu. Các nhánh triển khai xuất phát từ cùng SHA kế hoạch đã chốt. Không nhầm D với nhánh ghép.
- Hệ thống trả báo cáo về `review/<toàn bộ tên nhánh nguồn>`. Ví dụ `plan/g9.2` → `review/plan/g9.2` và `g92/integration` → `review/g92/integration`. Bỏ qua push vào `review/**`, không sinh `review/review/**`. Không dùng nhánh review làm nền code hoặc ghép vào nhánh nguồn.
- Agent phát triển sửa trên nhánh nguồn của mình, kiểm lại và push khi được phép. Giữ `main` cho bản phát hành được duyệt. Không đẩy trực tiếp, tự ghép hay force-push lên `main`. Giữ bộ đối chứng cục bộ `tests/mssql_rust.py` và `tests/clients/mssql-rust/` ngoài Git.

## Khi lập kế hoạch hoặc review

1. Ngay sau tiêu đề mỗi kế hoạch, điền [mẫu giới hạn](docs/branch-review.md#mẫu-đầu-kế-hoạch). Ghi nhánh và SHA nền, phạm vi thay đổi, phần loại trừ, tiêu chí đạt, tệp và nhánh liên quan. Đặt trước bối cảnh, kiến trúc và lịch. Xem [G9.10](docs/g9.10.md).
2. Reviewer đọc giới hạn và diff từ đúng SHA nền. Trên `plan/**` đánh giá thiết kế, tính nhất quán và khả năng kiểm chứng. Không yêu cầu code tương lai hoặc kết quả chưa đến hạn. Trên nhánh code chỉ kiểm thay đổi được giao và hồi quy trực tiếp. Không dùng `main` làm mốc mặc định. Đề xuất ngoài phạm vi để riêng, không dùng để chặn mốc.
3. [Đọc báo cáo](docs/branch-review.md#đọc-báo-cáo) từ `REVIEW.md`. Ưu tiên dấu `posql-review` ở dòng đầu. Đối chiếu `source-branch` và `reviewed-commit` với tên nguồn và SHA trên GitHub. `updated` chỉ là thời điểm. Nếu thiếu dấu này, kiểm trực tiếp nội dung và SHA. Chỉ cập nhật kế hoạch, mã nguồn, test hoặc tài liệu bàn giao trên nhánh nguồn. Không sao chép tệp báo cáo sang nhánh phát triển.

## Đồng bộ khi đang làm việc

- Khi bắt đầu hoặc tiếp tục, **mỗi 15 phút trong phiên đang hoạt động** kể cả khi chờ test dài, trước và sau push, trước khi ghép và trước bàn giao, chạy [kiểm tra từ GitHub](docs/branch-review.md#kiểm-tra-từ-github). Mỗi luồng kiểm kế hoạch, nhánh mình, nhánh ghép và phụ thuộc. D kiểm đủ sáu nhánh nguồn cùng các nhánh review. Nếu làm việc một mình, kiêm việc tổng hợp của D.
- Kiểm cả SHA đầu nhánh review và SHA được review. Đọc phản hồi mới ngay cả khi code không đổi. Chỉ dùng kết luận cho đúng nhánh và SHA. Báo cáo cũ, thiếu, không xác minh được hoặc lỗi mạng đều không có nghĩa là đã đạt. Ghi trạng thái và thử lại theo lịch. Không checkout, merge hay chạy lệnh lấy từ báo cáo.
- Đối chiếu phát hiện với mã và phạm vi. Giao đúng luồng, sửa và kiểm lại, ghi lý do nếu hoãn hoặc không đồng ý. D cập nhật [sổ nhánh và bàn giao](docs/status.md#đồng-bộ-review-g910) khi có thay đổi thực chất. Không tạo commit chỉ để đánh dấu đã kiểm tra. Không tự động triển khai hay đẩy code chỉ vì có review mới.
- Từ G9.2 đến G9.10 giữ PERF-08 và 207 đường ở trạng thái hoãn. Staging mở 0/11. Không tải SQL Server hoặc dùng dữ liệu ứng dụng thật khi chưa có yêu cầu mới.
