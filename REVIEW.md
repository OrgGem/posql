<!-- posql-review: source-branch=plan/g9.8 reviewed-commit=a5db7130dcec62b4dd35f54f2ff4a7da55ae93fd updated=2026-12-31T01:13:42Z -->
# Review: `plan/g9.8`

**Commit đã review:** `a5db713` (nối tiếp `b0d71c0`) · **So với:** `g97/integration` (`72b5b58`, nhánh cha thực sự — bản ghép G9.7 đã review xong, REG-97 giữ 51/53)

## Phạm vi thay đổi

Hai commit, toàn bộ tài liệu (28 file, ~1300 dòng thêm) — không có file `crates/`/`tests/` nào đổi. Thứ hai (`a5db713`, "resolve five review findings") sửa chính kế hoạch **trước khi tách nhánh và trước khi tôi review** — đây là một vòng tự rà soát nội bộ của nhóm, khác với chu trình review `review/<branch>` thông thường của tôi; đáng ghi nhận vì cho thấy kỷ luật kiểm tra chéo áp dụng cả trước khi gửi review, không chỉ sau. Giống `plan/g9.6`–`g9.7`, kế hoạch đi kèm chương trình Rust chạy thật (`docs/g9.8/preflight.rs`) cùng `commands.jsonl`/`compiler-v7.jsonl` đã ghim.

## G9.8 nhắm đúng khoảng trống kế tiếp: tải quan hệ (Include/eager-loading), không phải một lớp cú pháp đơn lẻ

G9.7 đọc đúng 54 nghiệp vụ nhưng tất cả đều trả **một** quan hệ phẳng. `docs/g9.8.md` nêu vấn đề bằng ví dụ cụ thể, dễ kiểm: tải đồng thời khách và đơn (`SELECT o.Id, …, c.Id`) tạo hai cột cùng tên `Id` khác giá trị/vị trí — v7 từ chối toàn bộ 12/12 lệnh loại này vì kiểm trùng nhãn, không phải vì thiếu một toán tử. Thêm 12/12 bị từ chối vì cần bảng dẫn xuất (phân trang cha trước khi nối), và 4/4 vì TOP(1) tương quan có thứ tự. Đây là phần "khoảng trống đã đo" nhất quán với cách G9.6/G9.7 từng mở đầu kế hoạch bằng số liệu đo thật thay vì suy đoán.

## Đã tự chạy lại phần có thể chạy của preflight, khớp byte-for-byte

Không có `dotnet` trong môi trường review nên không tự sinh lại `commands.jsonl` từ EF Core — nhưng file đã ghim sẵn trong commit, hash khớp `inputs.sha256` (`sha256sum --check` qua cả năm file). Dựng worktree sạch tại `g97/integration@72b5b58` (đã review), build `posql-compiler`/`posql-bench` bằng `cargo build --offline --locked`, biên dịch `preflight.rs` thật bằng `rustc` nối `--extern` vào các rlib vừa dựng, chạy trực tiếp với `commands.jsonl` đã ghim (bỏ qua đúng một bước cần `dotnet`, giữ nguyên phần còn lại của `preflight.sh`):

```
32 EF commands, 8 shapes, 40 int parameters, peak 80 tokens, 4 compiled with v7
T98.01 v7 Err("Unsupported SELECT feature")  T98.02 … T98.03 Err("Ambiguous output label") …
```

Không có diff với `compiler-v7.jsonl` đã ghim — khớp **chính xác** từng con số `acceptance.md` công bố (4/32 dịch được, 12 lỗi `Ambiguous output label`, 16 lỗi `Unsupported SELECT feature`, 80 token lớn nhất, cả sáu câu T98 bị từ chối). Xác nhận trên mã thật, không chỉ trên giấy: hai giả định nền tảng của ADR 0014 — v7 từ chối nhất quán các tổ hợp mới, và lý do từ chối đúng là trùng nhãn/thiếu bảng dẫn xuất/thiếu scalar có thứ tự chứ không phải lỗi parse — đều đúng trên `g97/integration`.

## Điểm thiết kế đáng khen

1. **Mỗi quyết định kiến trúc đều kèm phản ví dụ cụ thể giải thích vì sao không tái dùng được cấu trúc cũ**: "Nếu chuyển trang lên gốc, R57.01 chỉ còn một trong hai đơn. Nếu chuyển điều kiện của con ra WHERE ngoài, R59.04 mất cả sáu khách." — không chỉ nói "cần thiết kế mới" mà chỉ đúng dữ liệu nào sẽ sai nếu dùng lại `PageSpec`/`ScopedPlan` đơn giản. Đây là mức cụ thể đã thấy nhất quán từ G9.6–G9.7.
2. **Rút kinh nghiệm trực tiếp từ lỗi cache-theo-giá-trị của G9.7**: hợp đồng v0.15 (CHG-015) chuyển sang "một bảng slot cho toàn câu" thay vì cấp số slot theo từng khối — `docs/streams/b-compiler.md` nêu rõ ví dụ R59 (`@floor → $1` ở khối con rồi `@n → $2` ở khối ngoài, giữ đúng kể cả khi đảo thứ tự khai báo RPC) và yêu cầu "kiểm phản ví dụ đặt lại số slot từ đầu khi đổi khối" — áp dụng trực tiếp bài học "không tính cấu trúc theo phạm vi cục bộ" từ lỗi `Op::Slot` ở G9.7.
3. **Quy tắc chống nhân hàng cho collection được đặc tả đủ chặt để tự kiểm chứng**: "Yêu cầu khóa cha đầy đủ trước, tiếp theo khóa sắp xếp của con đủ phân biệt trong nhóm... Không coi FK đơn độc là thứ tự duy nhất." — cùng một lớp rủi ro với G9.6 ADR 0012 (chứng minh thứ tự qua JOIN), tái áp dụng đúng kỷ luật "suy từ cấu trúc catalog đã kiểm, không suy từ dữ liệu quan sát được".
4. **Nhận diện trước một điểm va chạm giữa cơ chế mới và cơ chế cũ**: "C dùng chỉ mục đếm theo từng cha như `Checked.scoped_counts`, **tránh áp giới hạn một hàng của COUNT toàn truy vấn trong `read_rows`**" — ADR tự chỉ ra COUNT-theo-từng-cha (nhiều hàng, mỗi hàng một con số) có thể bị nhầm với COUNT vô hướng toàn câu (luôn đúng một hàng) nếu dùng chung một cơ chế giới hạn, và tách riêng trước khi triển khai thay vì để lộ ra như một bug.
5. **Tự rà soát và sửa trước khi gửi review** (`a5db713`): A/D thống nhất dùng một bản DLL cho cả bước thu lệnh ngoại tuyến lẫn chạy qua TLS (tránh hai nguồn sự thật lệch nhau); D dựng quan hệ kỳ vọng trực tiếp từ fixture gốc thay vì so hàng phẳng, bắt được đúng lớp lỗi "tách khách 1 thành hai đối tượng" (R56.02) mà cách so hàng phẳng cũ sẽ bỏ sót.

## Rủi ro / góp ý cần cân nhắc

1. **Thứ tự dispatch mới (nguồn dẫn xuất ở FROM/JOIN trước `derived::applies`, scalar có TOP trước `scoped`, JOIN nhãn trùng trước đường quan hệ cũ) tiếp tục thêm một lớp rẽ nhánh nữa vào `catalog.rs::compile`**, giờ đã có 2 lớp cũ (G9.6: derived-wrapper, G9.7: tableless CASE/EXISTS) cộng thêm 3 điểm rẽ mới. ADR đã nêu đúng các ca hồi quy cần giữ (R35–R38, R61) và nói "Từ chối tổ hợp không hỗ trợ ngay tại đường đã chọn. Không thử các compiler lần lượt" — nhất quán với kỷ luật đã có — nhưng vì số điểm rẽ đã tăng lên đáng kể qua bốn mốc liên tiếp, đáng đề nghị `g98/b-compiler` viết một bộ thử dispatch tổng hợp duy nhất liệt kê **toàn bộ** các dạng đầu câu dễ nhầm lẫn (không chỉ cặp mới-cũ của riêng G9.8) thay vì chỉ thêm ca rời rạc mỗi mốc, để một thay đổi thứ tự rẽ nhánh trong tương lai không vô tình phá vỡ một ranh giới đã đóng ở mốc trước mà không bị phát hiện ngay.
2. **`Checked.scoped_counts` (điểm 4 ở trên) là cơ chế mới chưa có trong `read_rows` hiện tại** — ADR mô tả đúng nhu cầu nhưng chưa có mã để kiểm độc lập xem việc tách chỉ mục này có vô tình ảnh hưởng tới đường COUNT vô hướng cũ (G9.5 scalar subquery, không qua `BlockPlan`) hay không. Đáng là một ca kiểm minh nhiên khi `g98/c-postgres` triển khai: chạy cả COUNT-theo-cha mới và COUNT vô hướng cũ trong cùng phiên, xác nhận không chia sẻ nhầm trạng thái.

## Kết luận

Thiết kế nhất quán với triết lý "mở một lớp khả năng mỗi mốc, chứng minh bằng phản ví dụ cụ thể, rút kinh nghiệm trực tiếp từ lỗi mốc trước" đã xuyên suốt từ G9.2. Phần có thể xác minh độc lập (tỷ lệ 4/32, 12+16 lý do từ chối, 40 tham số, 80 token, T98 6/6) khớp chính xác qua chạy lại trên mã thật tại `g97/integration@72b5b58`. Không có vấn đề chặn mốc; hai điểm ở "Rủi ro" nên thành test case cụ thể khi triển khai, không cần sửa kế hoạch trước khi tách nhánh.
