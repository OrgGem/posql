<!-- posql-review: source-branch=plan/g9.10 reviewed-commit=dd4dd74ab0819ed5a538f138fd7381cb29e2fd6b updated=2027-01-02T11:11:32Z -->

# Review `plan/g9.10` (lọc theo danh sách khóa trong ORM và T-SQL)

## Phạm vi và nền

Nhánh mới, hai commit so với nền `g99/integration@ed4d537`: `a4d3bdf` (nội dung kế hoạch) và `dd4dd74` (cập nhật sổ nhánh sau khi năm review G9.9 của tôi được push — commit đang review). Xác nhận bằng `git diff --stat` rằng không có file `.rs` nào ngoài `docs/` bị đổi. Kế hoạch mở format 10: lọc theo danh sách khóa (`IN`/`NOT IN` hằng số mở rộng tới 32 phần tử, và mảng JSON qua `OPENJSON`/`EXISTS` có bù NULL) dùng chung cho ORM và T-SQL độc lập.

## Xác nhận `dd4dd74` trích dẫn đúng năm review G9.9 của tôi

`docs/status.md@dd4dd74` liệt kê cả năm SHA review tôi đã push cho G9.9 (`06336a2`/`13c958e`/`44a81ec`/`367a607`/`a083030` cho a-tds/b-compiler/c-postgres/d-integration/integration) — tôi đã tự `git rev-parse` cả năm nhánh `review/g99/*` và xác nhận khớp chính xác byte-for-byte. Mục "A1 còn thiếu bằng chứng GitHub Actions" cũng xác nhận đúng điểm tôi nêu ở review `g99/a-tds` và `g99/integration`: "API trả 0 lượt chạy trên từng SHA trong bảng" — đội đã tự gọi GitHub API kiểm tra, không chỉ tin lời tự thuật của A.

## Độc lập xác minh số liệu tiền kiểm

`docs/g9.10/inputs.sha256` khớp hash SHA-256 thực tế của cả năm file đã commit. Build `posql-core`/`posql-catalog`/`posql-compiler`/`posql-postgres`/`posql-bench` qua `cargo build --offline --locked`, biên dịch `docs/g9.10/preflight.rs` bằng `rustc --extern` liên kết trực tiếp rlib (bỏ qua bước `python3 lab.py --build-client` cần `dotnet` — không có trong môi trường review — dùng thẳng `commands.jsonl` đã commit):

```
PASS EF commands and v9 compiler baseline (no TDS) — không có diff với compiler-v9.jsonl
F09-10: 7 steps, 5 links (fixture only)
EF: 11/32 compiled on v9, 16 shapes, 64 binds, peak 86 tokens
T910: 2/10 compiled on v9
```

Khớp chính xác với số liệu công bố ở `acceptance.md` ("Compiler nhận R73, R74, R75.01, .02 và .04 cùng T910.03–04" = 4+4+3 = 11 lệnh, 2/10 T-SQL).

## Đánh giá thiết kế

**Hai điểm ngữ nghĩa SQL ba-giá-trị cổ điển, dễ làm sai, được xử lý đúng và có ca kiểm tường minh — đáng ghi nhận:**

1. **`NOT IN` với mảng rỗng.** ADR 0016 dịch `NOT IN` qua mảng thành `NOT (c = ANY($n::int4[]))`. Khi mảng rỗng, `c = ANY('{}')` luôn là `FALSE` (không phải `NULL`) với mọi `c`, nên `NOT FALSE = TRUE` — tức **giữ lại toàn bộ hàng**, không loại bỏ gì. Đây chính xác là hành vi R77 yêu cầu ("Đơn ngoài tập khách, NOT IN mảng rỗng giữ cả sáu đơn") và khác với một lỗi rất phổ biến khi người ta lầm tưởng mảng rỗng sẽ khiến `NOT IN` loại bỏ tất cả hoặc trả NULL. ADR còn tự ghi chú tường minh: "Không thay bằng phép phủ định EXISTS" — tức không dùng một phép biến đổi logic có thể đổi ngữ nghĩa NULL một cách tinh vi.
2. **So sánh có bù NULL trong `EXISTS`** (`j.v IS NULL AND o.PreviousOrderId IS NULL` ở phía LINQ) được dịch thành `x.v IS NOT DISTINCT FROM c` ở phía PG — đúng toán tử PostgreSQL chuyên dụng cho so sánh NULL-an-toàn, thay vì ghép thủ công `(x.v = c OR (x.v IS NULL AND c IS NULL))` dễ sai khi có thêm điều kiện bao quanh. T910.05–08 kiểm đủ bốn cách tính khác nhau trên cùng một mảng `[101,null]` (NOT IN, IN, EXISTS bù NULL, NOT EXISTS bù NULL) — đúng bốn tổ hợp logic cần phân biệt.

**Kỷ luật dispatch thuần cấu trúc tiếp tục được giữ**, đúng nguyên tắc đã thấy ở ADR 0015: "Chọn đường mới khi gặp nguồn OpenJsonTable ở bất kỳ vị trí nào hoặc danh sách số nguyên vượt miền cũ" — tín hiệu dựa trên cấu trúc AST (loại nguồn, độ dài danh sách), không dựa vào tên biến hay giá trị bind.

## Rủi ro và điểm cần làm rõ

1. **Câu "IN qua mảng luôn đánh dấu có thể NULL vì giá trị thay đổi từng lần bind" (mục "Hợp đồng giữa B và C") chưa nói rõ nullable của cái gì.** Nếu đây là nullable của bản thân kết quả boolean của phép `IN` dùng làm điều kiện lọc (WHERE), nó không có ý nghĩa thực tế vì điều kiện lọc không bao giờ xuất hiện như một cột output cần khai báo nullable cho client. Nếu đây là nullable của một cột SELECT có liên quan gián tiếp (ví dụ một cột dùng trong phép so sánh cũng được chiếu ra), cần một ví dụ cụ thể trong ADR để B/C không tự suy diễn khác nhau — giống đúng loại mơ hồ tôi từng nêu ở R72 của G9.9 (ở đó đã được làm rõ bằng cách chỉ ra SQL thật). Nên bổ sung một dòng ví dụ cụ thể (câu SQL + cột nào mang cờ gì) trước khi B/C triển khai độc lập.
2. **Giới hạn tổng slot (32) khi một câu vừa có IN rời 32 phần tử vừa có JOIN hoặc mảng khác chưa có ví dụ số liệu cụ thể trong ADR** — mục "Duy trì trần chung... Không tăng các giới hạn khác" xác nhận không nới trần, và `REJ-910` có kiểm "tràn ngân sách tổng", nhưng ADR không tự đưa ra công thức "IN rời chiếm N slot, mỗi mảng chiếm 1 slot, cộng dồn phải ≤32" một cách tường minh như cách ADR 0015 đã làm rõ bảng miền phép toán. Đây là điểm nên làm rõ thành một dòng hợp đồng cụ thể (giống cách ADR 0015 lẽ ra nên làm ngay từ đầu cho R72) để tránh B/C phải tự suy luận công thức cộng dồn khi viết test `REJ-910`.

## Kết luận

Thiết kế xử lý đúng và có chủ đích hai cạm bẫy ngữ nghĩa SQL ba-giá-trị kinh điển (NOT IN rỗng, so sánh NULL trong EXISTS), với ca kiểm tường minh cho từng trường hợp — không lặp lại kiểu mơ hồ về precision đã thấy ở ADR 0015/R72. Số liệu tiền kiểm đã được xác minh độc lập khớp chính xác. Hai điểm nêu trên (ý nghĩa cờ nullable của đường mảng, công thức cộng dồn slot khi kết hợp nhiều nguồn danh sách) nên được làm rõ thành ví dụ cụ thể trước khi tách bốn nhánh triển khai, để tránh lặp lại kiểu mơ hồ suýt gây phân kỳ giữa B và C ở G9.9.
