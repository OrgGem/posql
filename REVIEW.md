<!-- posql-review: source-branch=plan/g9.4 reviewed-commit=d29c78c0799f7bea4995db63ff3507a630d851f7 updated=2026-12-26T14:50:00Z -->
# Review: `plan/g9.4`

**Commit đã review:** `d29c78c` · **So với:** `g93/integration` (`1ebeec6`, nhánh cha thực sự — bản ghép G9.3 đã review xong)

## Phạm vi thay đổi

Hai commit, 25 file, toàn bộ là tài liệu — không có file `crates/`/`tests/` nào đổi, đúng "Ngoài phạm vi" mà kế hoạch tự nêu. Review dưới đây đánh giá chất lượng bản thiết kế, không phải code flow.

## G9.4 mở đúng khoảng trống mà G9.3 để lại có chủ đích

G9.3 giới hạn biểu thức/JOIN ở một bảng hoặc một cặp bảng cố định. G9.4 mở rộng sang sáu bảng (`Customers`, `Regions`, `Products`, `Orders`, `OrderLines`, `Payments`) với GROUP BY/HAVING, bốn hàm tổng hợp, bốn phép tập hợp (UNION/UNION ALL/EXCEPT/INTERSECT) và tự-JOIN. Đây là bước tăng dần hợp lý tiếp theo, và kế hoạch xác định đúng vấn đề cốt lõi khiến bước này không thể chỉ "thêm một JOIN nữa": phải phân biệt **lần xuất hiện (occurrence) của một bảng trong câu lệnh** với **bảng vật lý cần khóa** — một bảng có thể xuất hiện nhiều lần (tự-JOIN `Orders` với chính nó để tìm đơn trước), và việc đếm/tổng hợp trên kết quả JOIN nhân bản hàng (một đơn có 2 dòng hàng × 2 khoản thanh toán = 4 hàng) nếu cộng trực tiếp sẽ đếm lặp.

## Điểm thiết kế đáng khen

1. **Công thức AVG(decimal) được đặc tả chính xác tới từng bước số học, tránh đúng bẫy "làm tròn hai lần"**: ADR 0010 viết rõ `t=max(s,6)`, `N=COUNT(x)`, `A=SUM(x)×10^t`, rồi hệ số kết quả là `sign(A) × div(2×abs(A)+N, 2×N)` — một công thức làm tròn-nửa-lên dùng số nguyên thay vì chia nổi rồi làm tròn kết quả (sẽ sai số kép: PG làm tròn phép chia NUMERIC, rồi Rust làm tròn lần hai khi ép kiểu). Việc đặc tả tới mức công thức cụ thể, không chỉ mô tả bằng lời, giảm hẳn rủi ro mỗi luồng hiểu một kiểu rồi ra kết quả khác nhau ở biên.
2. **Luật NULL-mở rộng cho LEFT/RIGHT/FULL JOIN được viết tường minh theo hướng lan truyền, không chỉ "cột phía ngoài là nullable"**: "Cột phản hồi lấy nullable khai báo hoặc cờ bù từ bất kỳ cạnh nào phía trên" — tức với FULL JOIN ba bảng, một cột ở giữa chuỗi JOIN có thể trở thành nullable do một cạnh xa hơn tạo ra NULL-extension, không chỉ do cạnh liền kề nó. Đây là chi tiết dễ bị bỏ sót nếu chỉ nghĩ theo từng cặp JOIN độc lập.
3. **GROUP BY/HAVING áp dụng đúng luật phụ thuộc hàm chặt hơn cả một số RDBMS thực tế**: "mọi cột ngoài aggregate trong phép chiếu, HAVING và ORDER BY phải thuộc khóa, **kể cả khi ẩn trong CASE hoặc COALESCE và kể cả khi PG suy ra phụ thuộc hàm từ PK**" — tức cố tình không tận dụng tính năng PG cho phép SELECT một cột không thuộc GROUP BY nếu nó phụ thuộc hàm vào PK đã nhóm (PostgreSQL hỗ trợ việc này, SQL Server thì không) — giữ đúng tinh thần "không mô phỏng SQL Server bằng cách dựa vào hành vi PG rộng hơn chuẩn", nhất quán với toàn bộ triết lý "lab tường minh, không suy luận ngầm" đã theo từ G9.2.
4. **Giới hạn phép tập hợp vừa đủ để an toàn, không quá rộng**: chỉ 2 nhánh SELECT phẳng, một bảng mỗi nhánh, không cho phép trộn toán tử hay ORDER BY cục bộ trong từng nhánh — tránh đúng các trường hợp mơ hồ về thứ tự ưu tiên toán tử tập hợp (SQL Server và PostgreSQL có độ ưu tiên UNION/INTERSECT/EXCEPT hỗn hợp khác nhau khi không có ngoặc, một nguồn lỗi tương thích kinh điển).
5. **BENCH-94 đưa đo hiệu năng vào từ S0 thay vì dồn tới cuối như lịch sử PERF-08/G8.1** — tái sử dụng đúng hạ tầng đã có (lịch đo A/A, A/B đảo thứ tự, điều phối theo tiến độ) nhưng tách hẳn khỏi 324 ca chức năng, không để điểm hiệu năng ảnh hưởng tiêu chí đạt/không đạt. Đây là cải tiến quy trình thực sự: phát hiện truy vấn chậm ngay khi mở từng bước thay vì chỉ biết sau khi cả mốc đã xong (đúng bài học mà PERF-08 để lại và được ghi nhận rõ trong phần "Phần giữ lại từ PERF-08").

## Phản hồi trực tiếp hai góp ý từ review `plan/g9.3` trước

1. Tôi từng nêu: tài liệu G9.3 chưa nói rõ literal âm vượt phạm vi i32 được xử lý ra sao. ADR 0009 (được sửa trong cùng commit này) nay ghi rõ: "Từ chối cả `2147483648` và `-2147483649`, kể cả khi so với cột bigint như Sku. `-2147483648` vẫn hợp lệ. Dùng tham số bigint nếu vượt miền int" — đúng hướng an toàn tôi đã dự đoán khi đọc code thực tế của B ở G9.3, nay được ghi tường minh vào tài liệu.
2. Tôi từng nêu ví dụ cần làm rõ: CASE với điều kiện trên cột NULL được (ví dụ `Active = CAST(1 AS bit)` khi `Active` NULL) có ảnh hưởng tới cách tính nullable của kết quả hay không. ADR 0009 nay bổ sung chính xác ví dụ R12 tôi nêu: "CASE lấy hợp khả năng NULL của hai nhánh THEN và ELSE... Khi Active là NULL, điều kiện UNKNOWN đi vào ELSE. Khả năng NULL của điều kiện không làm đổi kiểu hoặc cờ NULL của hai nhánh" — xác nhận đúng cách hiểu tôi đã suy ra từ đọc code, nay viết rõ thành quy tắc tường minh thay vì để người đọc tự suy luận.

## Rủi ro / góp ý cần cân nhắc

1. **Phạm vi G9.4 tiếp tục rất rộng cho một mốc** (6 bảng, JOIN nhiều nguồn + tự-JOIN, GROUP BY/HAVING, 4 hàm tổng hợp, 4 phép tập hợp, cộng thêm toàn bộ hạ tầng `posql-bench` mới), ước lượng 30 ngày cho riêng phần chức năng (chưa tính BENCH-94 chạy song song). Giống nhận xét ở G9.3, đây là khối lượng lớn nhưng được quản lý bằng lịch 6 bước có tiêu chí dừng rõ ràng theo từng bước (ví dụ S1: "Dừng nếu mất hàng, đếm lặp sai, rò cột hoặc khóa theo thứ tự SQL") — rủi ro về lịch, không phải lỗ hổng thiết kế.
2. **Cache PostgreSQL mở rộng thêm nhiều chiều khóa cùng lúc** (digest, epoch, SQL chuẩn hóa, "OID theo occurrence logic có lặp", cạnh JOIN, bên NULL-extend, dạng nhóm/set, nguồn từng đầu ra, chữ ký kiểu slot) — về mặt thiết kế là đúng hướng (tránh dùng nhầm statement đã prepare cho một cấu trúc khác), nhưng độ phức tạp của khóa cache này cao hơn hẳn so với G9.2/G9.3; đáng chú ý khi triển khai để đảm bảo logic so khớp khóa không bỏ sót trường nào (một khóa thiếu một chiều so sánh sẽ là lỗi dùng-lại-sai-statement rất khó phát hiện qua test thông thường, chỉ lộ ra khi đổi đúng chiều đó).

## Kết luận

Kế hoạch duy trì chất lượng cao, nhất quán với G9.2/G9.3 về cách tiếp cận (lab tường minh, không suy luận ngầm, mỗi phép mới có luật kiểm rõ ràng trước khi mở), và đã phản hồi trực tiếp, cụ thể cả hai góp ý từ review trước thay vì bỏ qua. Điểm nổi bật nhất là công thức AVG(decimal) đặc tả bằng số học tường minh và việc đưa đo hiệu năng vào từ đầu thay vì cuối mốc. Rủi ro chính là khối lượng công việc và độ phức tạp của khóa cache mở rộng, không phải lỗ hổng thiết kế. Không có gì trong kế hoạch này cần chặn lại trước khi bắt đầu tách nhánh code.
