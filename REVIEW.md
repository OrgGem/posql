<!-- posql-review: source-branch=plan/g9.5 reviewed-commit=7ad398f6c5d7ca17002fb31611923258a8e39000 updated=2026-12-26T21:00:00Z -->
# Review: `plan/g9.5`

**Commit đã review:** `7ad398f` · **So với:** `g94/integration` (`d35a2e1`, nhánh cha thực sự — bản ghép G9.4 đã review xong)

## Phạm vi thay đổi

Một commit, 29 file, toàn bộ tài liệu — không có file `crates/`/`tests/` nào đổi. Review dưới đây đánh giá chất lượng bản thiết kế, nhưng khác các mốc trước, kế hoạch này đi kèm **một chương trình Rust thật có thể chạy** (`docs/g9.5/preflight.rs`) — nên phần sau không chỉ đọc mà còn tự chạy lại để xác minh.

## G9.5 mở đúng khoảng trống còn lại: truy vấn lồng và CTE

G9.4 dừng ở JOIN phẳng tuyến tính (chuỗi occurrence) và phép tập hợp hai nhánh. G9.5 thêm EXISTS/NOT EXISTS/IN tương quan, scalar subquery (COUNT/MAX một cột không GROUP BY) và CTE không đệ quy (tối đa 2 định nghĩa, chuỗi tuyến tính). ADR 0011 xác định đúng vấn đề cốt lõi khiến đây không thể tái dùng `RelationPlan` hiện có: mô hình JOIN phẳng của G9.4 coi mỗi cạnh là một bảng mới trong CÙNG MỘT danh sách cột đầu ra phẳng, trong khi truy vấn lồng cần **phạm vi tên lồng nhau** (một SELECT con có thể dùng lại alias mà SELECT cha khác không nhìn thấy, và tương quan là một ràng buộc giữa hai phạm vi, không phải một cạnh JOIN sinh thêm cột).

## Đã tự chạy lại `preflight.rs` để xác minh độc lập, không chỉ tin lời khai

Đây là lần đầu tiên một kế hoạch (plan-only, chưa có code) đi kèm bằng chứng có thể tái hiện bằng máy. Đã dựng `g94/integration` (`d35a2e1`), chép `preflight.rs`/`shipment.toml`/`linq.md`/`cte.sql` vào đúng vị trí, biên dịch và chạy script `rustc`/`jq` y hệt tài liệu đưa ra:

```
R27 43 tokens, parsed, rejected on format 4
R28 44 tokens, parsed, rejected on format 4
R29 40 tokens, parsed, rejected on format 4
R30 63 tokens, parsed, rejected on format 4
R31 47 tokens, parsed, rejected on format 4
R32 43 tokens, parsed, rejected on format 4
R33 43 tokens, parsed, rejected on format 4
R34 49 tokens, parsed, rejected on format 4
T1 52 tokens, parsed, rejected on format 4
T2 74 tokens, parsed, rejected on format 4
```

**Khớp chính xác** với số token và kết luận mà `docs/g9.5/acceptance.md` công bố ("từ 40 đến 74 token có nghĩa... `compile_catalog` của G9.4 từ chối cả 10 với `Unsupported SELECT feature`"). Điều này xác nhận hai giả định nền tảng của toàn bộ ADR 0011 là đúng trên mã thật, không chỉ trên giấy: (1) `sqlparser 0.64`/`MsSqlDialect` hiện có đã đủ khả năng phân tích cú pháp cả 10 câu T-SQL lồng/CTE mới mà không cần sửa parser; (2) compiler G9.4 hiện tại từ chối chúng một cách **nhất quán và đúng tầng** (không parse lỗi, không rơi vào nhánh xử lý sai), nên mở rộng ở G9.5 là an toàn — không có rủi ro "âm thầm đã chạy một phần" trên các bản triển khai G9.4 hiện tại.

## Điểm thiết kế đáng khen

1. **Phạm vi tên có luật che/không che rất cụ thể, giải quyết đúng lớp lỗi dễ gặp nhất khi lồng truy vấn**: "Alias trong che alias ngoài cùng tên... Cấm nhìn sang alias của nhau. Cấm nhảy qua một tầng" — ba quy tắc này cùng nhau loại bỏ chính xác việc một SELECT con vô tình "nhìn thấy" cột ở một phạm vi không phải cha trực tiếp của nó, lớp lỗi khó phát hiện bằng test ngẫu nhiên vì nó phụ thuộc cấu trúc lồng cụ thể.
2. **IN/NOT IN và scalar subquery giữ nguyên ngữ nghĩa SQL chuẩn thay vì viết lại bằng JOIN/NOT EXISTS**: tiếp nối đúng triết lý đã thấy ở G9.4 cho UNION/EXCEPT — "Giữ cả NULL, không viết lại thành JOIN, NOT EXISTS hoặc tự lọc giá trị NULL. `x NOT IN (NULL, y)` không đúng khi `x <> y`" và với scalar subquery trả nhiều dòng: để PostgreSQL tự báo lỗi gốc `21000` thay vì gateway tự ý chọn một hàng hay LIMIT 1 — không che giấu một tình huống dữ liệu không nhất quán.
3. **Ngân sách bind slot được đặc tả tới từng ví dụ cụ thể theo thứ tự xuất hiện trong SQL nguồn**: "R30 có hai hằng 1 rồi `@n`, R27/R28 có `@n` rồi hằng 1, R33 có hằng 1 rồi `@n`" — mức chi tiết này gần như là test case viết sẵn trong ADR, giảm hẳn khả năng các luồng hiểu khác nhau về thứ tự slot khi triển khai.
4. **Mở rộng catalog thêm bảng thứ bảy (Shipments) không cần nâng phiên bản format**: giữ đúng tinh thần "mỗi phiên bản TOML mở một lớp cú pháp, không phải một lớp dữ liệu" đã nhất quán từ G9.2 — thêm bảng là thay đổi catalog bình thường (khởi động lại, không hot-reload), còn mở cú pháp lồng/CTE mới cần phiên bản mới.

## Rủi ro / góp ý cần cân nhắc

1. **Độ phức tạp của `ScopedPlan` là bước nhảy kiến trúc lớn hơn ba mốc trước** (`RelationPlan` của G9.4 là một chuỗi phẳng O(1) để duyệt; `ScopedPlan` là một cây với tối đa 6 SELECT, cạnh tương quan hai đầu, CTE theo thứ tự phụ thuộc) — kế hoạch đã nhận thức đúng rủi ro này qua bảng phương án (loại bỏ "chuyển query con thành JOIN" và "thực thi từng SELECT riêng" với lý do kỹ thuật rõ ràng), nhưng việc kiểm đủ nhánh `match` trên toàn bộ sáu crate khi thêm biến thể kế hoạch thứ ba (`scoped`, sau `join`/`relation`) sẽ là điểm rủi ro kỹ thuật cao nhất khi triển khai — một nhánh `match` bị bỏ sót ở C có thể khiến truy vấn lồng bị xác minh sai mà không lỗi biên dịch rõ ràng (sẽ cần nhìn kỹ khi review code thật).
2. **25 ngày cho một bước nhảy kiến trúc lớn hơn G9.4** (vốn đã mất 30 ngày cho một mô hình đơn giản hơn) có thể lạc quan, nhưng lịch 6 bước (S0-S6) có điều kiện dừng rõ ràng theo từng bước giảm thiểu rủi ro này giống các mốc trước.

## Kết luận

Kế hoạch duy trì chất lượng cao và nhất quán với G9.2-G9.4 (lab tường minh, luật rõ ràng trước khi mở cú pháp, không suy luận ngầm), đồng thời bổ sung một thực hành mới có giá trị thực sự: xác minh bằng chương trình chạy được thay vì chỉ mô tả bằng lời. Tôi đã tự chạy lại và xác nhận đúng cả hai giả định nền tảng của ADR 0011. Rủi ro chính là độ phức tạp kiến trúc của `ScopedPlan`, không phải lỗ hổng thiết kế. Không có gì trong kế hoạch này cần chặn lại trước khi bắt đầu tách nhánh code.
