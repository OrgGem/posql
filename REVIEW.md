<!-- posql-review: source-branch=plan/g9.9 reviewed-commit=8a3941d5f40a4b7530a546b4856f6c9014294303 updated=2027-01-01T03:11:30Z -->

# Review `plan/g9.9` (biểu thức ngày và số tiền cho ORM và T-SQL)

## Phạm vi và nền

Nhánh mới, chỉ một commit (`8a3941d`) so với nền `g98/integration@278d42c`. Xác nhận bằng `git diff --stat` rằng không có file `.rs` nào ngoài `docs/` bị đổi — đúng như kế hoạch tự mô tả ("Chỉ đổi tài liệu và dụng cụ tiền kiểm trên nhánh kế hoạch"). Đây là kế hoạch mở format 9: biểu thức ngày (`DATEPART`, `CONVERT`/`CAST date`, `DATEDIFF`) và số thập phân (`CAST decimal`, `+`, `−`, `×`, `COALESCE`) dùng chung ở cả SELECT lẫn WHERE, mở rộng `ReadProof`/`RelationPlan` thay vì thêm một resolver song song.

## Độc lập xác minh số liệu tiền kiểm

`docs/g9.9/inputs.sha256` khớp hash SHA-256 thực tế của cả năm file đã commit (`cases.json`, `commands.jsonl`, `compiler-v8.jsonl`, `flows.json`, `tsql.json`).

Build `posql-core`/`posql-catalog`/`posql-compiler`/`posql-postgres`/`posql-bench` qua `cargo build --offline --locked`, biên dịch `docs/g9.9/preflight.rs` bằng `rustc --extern` liên kết trực tiếp các rlib (bỏ qua duy nhất bước `python3 lab.py --build-client` cần `dotnet` — không có trong môi trường review — dùng thẳng `commands.jsonl` đã commit làm input thay thế):

```
PASS EF commands and v8 compiler baseline (no TDS)  — không có diff với compiler-v8.jsonl
F07–08: 8 steps, 6 links (fixture only)
40 EF commands, 10 shapes, 40 int parameters, peak 66 tokens, 4 compiled with v8
T99: 0/8 compiled with v8
```

Khớp chính xác với số liệu công bố ở `docs/g9.9/acceptance.md` ("40 DbCommand... Compiler format 8 nhận 4/40 lệnh EF, chỉ R63. 36 lần `Unsupported SELECT feature`. Đỉnh 66 token có nghĩa. T99 nhận 0/8"). Không kiểm được `reference.rs` (cần `tokio_postgres` kết nối PG thật qua `--lab`, không có Docker/PostgreSQL trong môi trường review) — giống giới hạn đã ghi ở mọi review kế hoạch trước.

## Đánh giá thiết kế

**Điểm tốt, tiếp nối đúng bài học từ các mốc trước:**

1. **Tín hiệu dispatch thuần cấu trúc AST.** Mục 3 của ADR liệt kê rõ: "Không xét tên bảng cụ thể, tên biến, dấu cách, giá trị RPC hay mã ca" khi quyết định một câu có thuộc đường `v9` mới hay không. Đây là quy tắc chống lại đúng loại lỗi đã từng xảy ra gián tiếp ở các mốc trước (dispatch vô tình phụ thuộc vào đặc điểm văn bản ngẫu nhiên thay vì cấu trúc ngữ nghĩa) — được viết thành luật tường minh thay vì để ngầm hiểu.
2. **Thứ tự toán hạng cố định theo cây T-SQL, tách khỏi thứ tự phát SQL.** "Với DATEDIFF(day, a, b), B và C đều duyệt a rồi b dù SQL phát b trừ a" — tức thứ tự slot/bind được neo vào cấu trúc cú pháp nguồn, không phụ thuộc cách PostgreSQL biểu diễn phép tính. Cùng tinh thần với lỗi `ReadOp::Slot` nullability-theo-giá-trị đã sửa ở G9.7: không để một thuộc tính cấu trúc (ở đây là thứ tự slot) bị suy ra từ một chi tiết trình bày (ở đây là thứ tự phát SQL).
3. **Slot cho hằng số tách theo từng lần xuất hiện** ("Hằng int và hằng decimal dùng slot riêng cho từng lần xuất hiện") — đúng nguyên tắc `BlockAtom::Literal` đã thêm ở G9.8 để tránh trộn hằng với biến bind dùng chung.
4. **Dùng hệ số `i128` xuyên suốt, tường minh cấm dùng `Number` của JavaScript/Tedious cho số rộng** — R68 cố ý chọn sản phẩm đạt `99999999999800000000.0001` để ép phải kiểm bằng hệ số nguyên chính xác ở cả Rust, PG, byte TDS và decimal .NET. Đây là một ca kiểm được thiết kế đúng mục đích (không phải test ngẫu nhiên tình cờ chạm biên).

**Rủi ro cụ thể — khoảng trống trong bảng miền phép toán (mục "Miền phép toán" của ADR 0015):**

Bảng chỉ định nghĩa `decimal(12,2) + hoặc − decimal(12,2) → decimal(13,2)` — đúng một cặp toán hạng cùng `(12,2)`. Nhưng R72 (một nghiệp vụ P0 bắt buộc, không phải phụ) được mô tả chính xác là: "so sánh **tổng** của hai giá trị `decimal(12,2)` với một cột bên kia JOIN rồi **trả hiệu**" — tức phải tính `(decimal(12,2) + decimal(12,2)) − decimal(12,2)`, và cột "Difference" đầu ra được quy định là `decimal(13,2)` (bảng giá trị ở `acceptance.md`: `R72 | ... | Difference decimal(13,2) | ...`).

Phép trừ thứ hai ở đây là `decimal(13,2) − decimal(12,2)` (tổng đã lên `(13,2)` trừ cho cột JOIN vẫn còn `(12,2)`) — **không phải** cặp `(12,2)/(12,2)` mà bảng miền phép toán định nghĩa. Nếu áp dụng máy móc quy tắc đã viết ("thêm một chữ số phần nguyên" cho phép `+`/`−`) lên cặp `(13,2)` và `(12,2)`, kết quả tự nhiên sẽ là `decimal(14,2)` (`max(13,12)+1 = 14`), không khớp `decimal(13,2)` mà `acceptance.md` yêu cầu cho R72. Mục "Kiểm trước và sau PostgreSQL" chỉ nói tới việc **so sánh** ở miền rộng hơn trong WHERE ("So chính xác ở miền rộng hơn, không ép tổng về kiểu của cột"), nhưng không nói rõ quy tắc kiểu/scale cho phép trừ thứ hai dùng để **chiếu** ra cột "Difference". Ghi chú ở `acceptance.md` ("Ca này phát hiện ép tổng ngược về d") xác nhận đây là một ca cố ý kiểm tra độ chính xác kiểu, nhưng không tự nó nêu công thức đúng.

Đây là khoảng trống cần D làm rõ trước khi B/C triển khai độc lập: nếu không có một dòng hợp đồng tường minh cho phép toán hỗn hợp precision (ví dụ "kết quả `+`/`−` luôn giữ nguyên `(p,s)` của toán hạng rộng hơn khi toán hạng kia có `p` nhỏ hơn hoặc bằng, chỉ cộng thêm một chữ số khi cả hai cùng `p`"), B và C có thể tự suy ra hai công thức khác nhau cho cùng một phép tính — một bên cho ra `(13,2)`, một bên `(14,2)` — và chỉ phát hiện ra khi chạy thử R72 ở S3, muộn hơn cần thiết.

## Rủi ro và giới hạn khác

1. **T99.06 và T99.08 cần xét cả điều kiện (WHERE) và cây bao ngoài (SELECT) cùng lúc** để quyết định dispatch — mục 3 của ADR tự nêu đây là trường hợp khó, nhưng không có ví dụ cụ thể nào minh hoạ chính xác thuật toán gộp hai cây sẽ quyết định thế nào khi WHERE và SELECT "bất đồng" về tín hiệu dispatch (ví dụ SELECT chỉ có cột trực tiếp cũ nhưng WHERE có phép `DATEDIFF` mới). Nên làm rõ bằng một ví dụ phủ định trước khi B viết dispatcher.
2. **"Một đường duy nhất chịu trách nhiệm cho cả câu"** — đúng nguyên tắc tách bạch, nhưng khi kết hợp với rủi ro #1 ở trên (gộp tín hiệu WHERE+SELECT), cần một quy tắc tất định rõ ràng hơn là "xét cả hai" để tránh B và C hiểu khác nhau về câu nào rơi vào đường nào.
3. Không có vấn đề về phạm vi hay an toàn (không DML, không SQL Server, không dữ liệu thật) — đúng kỷ luật đã thấy xuyên suốt các mốc trước.

## Kết luận

Thiết kế kế thừa đúng và cẩn trọng các bài học từ G9.7/G9.8 (dispatch theo cấu trúc thuần, slot theo lần xuất hiện, thứ tự toán hạng neo vào cú pháp nguồn, dùng số nguyên chính xác thay vì số dấu phẩy động). Số liệu tiền kiểm đã được xác minh độc lập khớp chính xác. Một khoảng trống cụ thể, có bằng chứng số học rõ ràng (R72: `(13,2) − (12,2) → (13,2)` không khớp quy tắc `+1` chữ số đã viết cho cặp `(12,2)/(12,2)`) nên được D làm rõ thành một dòng hợp đồng tường minh trước khi tách bốn nhánh triển khai, để B và C không tự suy luận khác nhau.
