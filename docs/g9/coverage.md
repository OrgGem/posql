# Ma trận chức năng đọc G9

[Điểm vào G9](../g9.md) · [Hợp đồng TDS](tds.md) · [ADR catalog](../decisions/0006-catalog.md) · [ADR compiler](../decisions/0007-resolved-plan.md)

**Đây là phạm vi cần kiểm, chưa phải danh sách tính năng đã chạy được.** Mỗi nhóm có ca trả kết quả và ca từ chối hoặc lỗi. Phân biệt lệnh chỉ qua parser, lệnh sinh được SQL, lệnh chạy đúng qua PG và kết quả đúng ở client thật. Không tự suy ra kiểu tham số đã hoạt động từ việc trả được cột cùng kiểu.

**[G9.10 · Lọc theo tập khóa](../g9.10/results.md)**. [R73–80 và T910](../g9.10/acceptance.md#lệnh-và-đáp-án) bao gồm IN rời tới 32 vị trí, OPENJSON có WITH int và đường dẫn `$`, EXISTS có bù NULL, một JOIN theo FK và hai mảng độc lập. Tối đa 256 int32 hoặc null mỗi mảng. [F09 và F10](../g9.10/flows.json) lấy khóa từ kết quả vừa đọc, kể cả khi thay đổi dữ liệu. Chưa hỗ trợ OPENJSON như nguồn bảng tùy ý, TVP hoặc danh sách chuỗi.

**[G9.9 · 72 nghiệp vụ, 876 lượt đọc](../g9.9/results.md)**. R63 giữ bốn lượt đọc giá. [R64–72](../g9.9/acceptance.md#giá-trị-và-metadata) thêm 36 lượt đúng trên mỗi client. Format 9 hỗ trợ DATEPART, DATEDIFF theo ngày, CONVERT hoặc CAST sang date, phép cộng, trừ, nhân và COALESCE trong [miền đã kiểm](../decisions/0015-g99.md). Dùng trong SELECT và WHERE trên một bảng hoặc một INNER/LEFT JOIN theo FK. Chưa ghép phép mới vào nhóm, khối con hoặc hàm cửa sổ. Chưa hỗ trợ chia, ép tùy ý hoặc mọi cặp precision/scale. Khi cần số thập phân rộng, lưu ý [giới hạn của Tedious](../g9.9/tds.md).

**[G9.8 · 62 nghiệp vụ đã kiểm](../g9.8/results.md)**. [Đối chứng trên G9.7](../g9.8/acceptance.md) chỉ qua R61 trong nhóm bổ sung. Với format 8, cả ba client qua 32/32 ca R55–R62. [Sáu câu T98](../g9.8/tsql.json) kiểm riêng tự nối, khóa ghép, hai khối con, nhãn lặp và nhiều scalar.

| Ứng dụng đọc | Đã xác nhận trong lab | Giới hạn còn lại |
|---|---|---|
| R55, R60 · `Include` và `ThenInclude` | Một tham chiếu và chuỗi tới vùng tùy chọn. Giữ 2–3 nhãn Id và bit NULL, false, true | Cần chỉ nguồn rõ ràng. Từ chối hai alias đầu ra tường minh trùng nhau |
| R56–R59 · Collection | Trang cha trước JOIN, lọc ngoài và trong khối con, danh sách rỗng, giữ thứ tự. EF kiểm cả tracking | Một cạnh có thể nhân hàng. Chưa mở nhiều collection đồng cấp, split query, APPLY, cửa sổ hay lấy n con từng cha |
| R61–R62 · Scalar | COUNT(*) và TOP(1) có tương quan FK, kiểm chiều sắp xếp và khóa phân xử | Một mức con, chưa xử lý subquery tùy ý. Không tự suy thứ tự khi thiếu khóa |
| F05–F06 · Chuỗi đọc | 8 bước và 7 liên kết trên mỗi client. Kết quả thật quyết định đầu vào tiếp theo | Từng SELECT có giao dịch PG chỉ đọc riêng. Chưa có snapshot xuyên quy trình |

Giữ G9 mở. Bước tiếp theo cần ưu tiên lệnh thực còn thiếu, gồm danh sách tham số lớn, ngày giờ, số học decimal và collation. Không lấy tỷ lệ 186/186 trong tập tổng hợp làm tỷ lệ thay thế MSSQL.

**[G9.7 · Đã kiểm qua ba client](../g9.7/results.md)**. 54 nghiệp vụ trên bảy bảng, 220 biến thể mỗi client, 12 quy trình và 16 CTE ngoài mẫu chính. [R43–R54](../g9.7/acceptance.md#lệnh-orm-và-kết-quả-phải-giữ) bổ sung 144 lượt, trong đó 80 lượt trước đây bị từ chối ở format 6. EF Core và Dapper dùng chung SqlClient. Tedious kiểm độc lập trên TDS. Chỉ tính số ca chạy thực với bộ dữ liệu tổng hợp.

**[G9.6 · Đã kiểm qua TDS](../g9.6/results.md)** thêm 96 lượt R35–R42 trên ba client. [Tra 42 nghiệp vụ và hai nhóm CTE](../g9.6/results.md#kết-quả-từng-nghiệp-vụ). Đạt 126/126 tổ hợp trong lab. Chưa có tập nghiệp vụ thật để tính tỷ lệ thay thế.

| Nhóm | Đã kiểm đến G9.7 | Vẫn cần triển khai hoặc quyết định phạm vi |
|---|---|---|
| Thứ tự và trang | TOP, OFFSET/FETCH, tiếp sau khóa, chiều và NULL với khóa int | Phân trang set, CTE, RIGHT/FULL, khóa sắp xếp ngoài miền và các tổ hợp chưa kiểm |
| Tên, JOIN, nhóm, tầng lồng | DISTINCT đồng nhất, EXISTS trả bit, đếm có điều kiện sau LEFT JOIN, nhóm sau JOIN có HAVING và trang theo khóa | Include và truy vấn lồng phức tạp, derived table tổng quát, cửa sổ, FK ghép |
| Kiểu, so chuỗi và biểu thức | CASE int đến 4 nhánh, IN int dương đến 20 mục, tiền tố ordinal theo cột, so giá decimal(12,2) | LIKE tổng quát, collation SQL Server, OPENJSON, số học decimal và hàm ngày giờ |
| Đọc một bản ghi | First có thứ tự, Single với TOP(2) trên đủ PK int kể cả khóa ghép | Chưa bao phủ mọi Single hay xử lý nhiều kết quả không có bằng chứng duy nhất |
| Luồng nghiệp vụ | Truyền giá trị giữa lệnh trên một phiên, lọc và phân trang, đếm và tra cứu | SaveChanges, transaction client, thủ tục, nhiều lệnh, migration và schema tooling |
| Ứng dụng thật | Giữ các kiểm tra tổng hợp ở lab | Q-01/Q-03/Q-04, đối chứng SQL Server và staging. Không suy tỷ lệ hoàn thiện từ số câu đã viết |

**[G9.5 · Format 5 trong lab](../g9.5/results.md)** đã kiểm thêm 96 ca cho R27–R34 trên ba client và 16 lần CTE riêng. [Điều kiện và các ô còn mở](../g9.5/acceptance.md#quyết-định-về-ma-trận-g9) tách phần đề xuất hoãn khỏi phần được chứng minh.

**[G9.4 · Format 4 đã kiểm trong lab](../g9.4/results.md)** chạy R01–R26 qua TDS trên ba client. [12 lệnh mới](../g9.4/linq.md) · [Đối chiếu fixture](../g9.4/fixture.md). RIGHT/FULL, COUNT(cột), AVG số nguyên và biên kiểu có [nhóm kiểm riêng](../g9.4/acceptance.md#nhóm-kiểm-bắt-buộc-ngoài-ma-trận). Chưa mở paging trên JOIN, chuỗi trong khóa loại trùng, nhiều tầng tập hợp, khóa ngoại ghép hoặc truy vấn lồng.

**[G9.3 · Format 3](../g9.3/results.md)** đã kiểm R01–R14 trên ba client. [R07–R14](../g9.3/linq.md) dùng bigint, tinyint, smallint, bit, decimal(12,2), date, datetime2(3), GUID, varbinary(16), nvarchar(80), real và float(53). Phép lọc và chiếu mở rộng cho một bảng. [Ca biên ở Rust và PG](../g9.3/acceptance.md) có miền rộng hơn. [Giới hạn kiểu và toán tử](../decisions/0009-g93.md#giới-hạn-còn-lại) còn mở. Số ca đạt trong lab không đo tỷ lệ phủ ứng dụng thật.

**[G9.2 · Format 2](../g9.2/results.md)** đã kiểm thêm tham số nvarchar(n), lọc tên theo chính sách được duyệt, `COUNT(*)` và một quan hệ FK với INNER hoặc LEFT JOIN. [Quy tắc so bằng](../g9.2/runbook.md) phân biệt hoa thường và dấu. Các kiểu và phép toán bên dưới vẫn là mục tiêu mở rộng trừ phần đã có bằng chứng.

**Đã kiểm trong [G9.1](results.md).** Một bảng, bind int, đầu ra int, nvarchar(50) và bit, tên có định danh, điều kiện số nguyên, TOP và OFFSET/FETCH. Ba client đạt R01–R03. Bit và bí danh của Regions được kiểm riêng qua SQLBatch của Tedious. Chưa mở bind chuỗi hoặc phép so sánh chuỗi. [Hợp đồng khả dụng](runbook.md) ghi rõ giới hạn.

## Kiểu và phép chuyển

| Nhóm | Kiểu logic cần phủ | Ánh xạ PG dự kiến và lỗi phải thử |
|---|---|---|
| Số nguyên | tinyint, smallint, int, bigint | int2 có kiểm 0–255 cho tinyint, int2, int4, int8. Kiểm dấu, NULL, giá trị biên, số học tràn và kiểu kết quả |
| Số thập phân | decimal(p,s), numeric | numeric có precision và scale xác định. Giới hạn p ≤ 38 theo SQL Server, kiểm làm tròn âm/dương, cộng, nhân, chia, AVG, tràn trước và sau chuyển. Không đi qua float |
| Số gần đúng | real, float(n) | float4 hoặc float8 theo miền n. Ghi sai số cho phép theo loại phép tính. Từ chối giá trị đặc biệt chưa có hợp đồng |
| Văn bản | char, varchar, nvarchar, text | char/varchar/text trong PG không tự đảm bảo cùng chiều dài byte, mã trang, đệm cuối hay giới hạn UTF-16. Kiểm dấu tiếng Việt, chuỗi rỗng, emoji, chuỗi dài và NULL. Kiểu text cũ có hạn chế riêng |
| Ngày và giờ | date, datetime, datetime2, datetimeoffset | date, timestamp và timestamptz tùy chính sách. Kiểm miền, bước làm tròn datetime, phần giây thứ 7 của datetime2 và offset gốc. PG chính xác tới microsecond, timestamptz không lưu offset ban đầu. Cần biểu diễn bổ sung hoặc từ chối khi mất thông tin |
| Nhị phân và định danh | varbinary, uniqueidentifier | bytea và uuid. Kiểm chuỗi byte rỗng, kích thước, thứ tự byte trên TDS, phép sắp xếp GUID và giới hạn trước khi mở ORDER BY |
| Logic | bit | boolean, gồm NULL. Kiểm 0/1 trên dây, phép ép kiểu và điều kiện của CASE |

**Hợp đồng mỗi kiểu.** A chốt mã wire, khai báo RPC, độ dài, metadata và NULL. B chốt độ ưu tiên kiểu, kết quả phép toán, so sánh và giá trị hằng. C chốt kiểu bind, OID, typmod, miền giá trị và cách đọc. D đối chiếu cả kiểu .NET và driver độc lập, giá trị ngay hai phía biên và lỗi. Dữ liệu chưa có đối chứng thật chỉ được đánh dấu đã qua lab.

Đối với bigint và decimal, so với giá trị chuẩn chính xác trước bước chuyển kiểu có thể mất dữ liệu. JavaScript Number chỉ bảo đảm số nguyên chính xác tới 2^53−1. System.Decimal có khoảng 28–29 chữ số có nghĩa. Kiểm đường đọc giữ nguyên độ chính xác của từng driver hoặc công bố miền bị giới hạn. Một kết quả khớp sau khi hai phía cùng làm tròn chưa chứng minh được tương thích.

## Truy vấn

| Nhóm | Phạm vi | Ca bắt buộc |
|---|---|---|
| Tên và phép chiếu | Schema, bảng, cột, alias tường minh và ngầm, tên đặt trong ngoặc vuông, bí danh do ORM tạo | Tên trùng, cột mơ hồ, ký tự cần trích dẫn, tên dài, cột không có quyền và thứ tự cột khi tập rỗng |
| Điều kiện | AND, OR, NOT, IN, BETWEEN, LIKE, IS NULL và IS NOT NULL | Độ ưu tiên, logic ba trị, NOT IN có NULL, BETWEEN gồm hai đầu, escape và mẫu ngoặc vuông. EF có thể dùng OPENJSON hoặc nhiều tham số cho danh sách. Chỉ mở dạng đã kiểm |
| So sánh chuỗi | Collation theo cột và quy tắc ép kiểu rõ ràng | Phân biệt hoa thường độc lập với dấu và khoảng trắng cuối. Tách chuẩn hóa tên khỏi so sánh dữ liệu. ILIKE hoặc citext không bảo đảm tương đương collation SQL Server |
| Biểu thức | CASE, COALESCE, ISNULL, phép toán theo kiểu | Độ dài chuỗi, kiểu ưu tiên, mẫu NULL có kiểu, chia cho 0, khác biệt kiểu trả về ISNULL và COALESCE |
| JOIN | INNER, LEFT, RIGHT, FULL, self join, nhiều bảng, ON là cây điều kiện đã duyệt | Một–nhiều, không có hàng khớp, predicate ở ON so với WHERE, nullability phát sinh. Giới hạn số nguồn và độ phức tạp |
| Nhóm | GROUP BY, HAVING, DISTINCT, COUNT, SUM, AVG, MIN, MAX | COUNT(*) và COUNT(cột), AVG(int), nhóm NULL, tập rỗng, tràn, collation khi loại trùng |
| Thứ tự và trang | ORDER BY nhiều khóa, TOP hằng/biến, OFFSET/FETCH, khóa tiếp nối | NULL theo từng chiều, khóa trùng, biên âm, LIMIT 1001 để phát hiện vượt hạn mức nội bộ khi thích hợp. Không lặng lẽ cắt dữ liệu |
| Tập hợp | UNION, UNION ALL, EXCEPT, INTERSECT | Kiểu chung, nhãn cột từ nhánh đầu, trùng và NULL, sắp xếp kết quả cuối. So đa tập khi không có ORDER BY |
| Lồng | Subquery vô hướng trong SELECT/WHERE, EXISTS, tương quan, CTE không đệ quy | 0/1/nhiều hàng, che tên, phạm vi ngoài, số nút và độ sâu. Chặn CTE đệ quy đến khi có hợp đồng riêng |

## Cách tính độ phủ

1. Khóa danh sách theo mã luồng, phiên bản ứng dụng và driver. Ghi cả việc khởi tạo, các lệnh bắt buộc, tham số, kết quả, metadata, lỗi và dọn. Không lưu thông tin kết nối, SQL ứng dụng chưa ẩn danh hoặc dữ liệu cá nhân. Lưu câu SQL đầy đủ chỉ với fixture tổng hợp do nhóm tạo.
2. Duy trì bốn trạng thái cho nghiệp vụ gồm đạt, trượt, bị chặn do bước trước và chưa thử. Tất cả ca đã chốt đều nằm trong mẫu số. Đếm riêng ca từ chối đúng chính sách. Ví dụ, driver dừng khi khởi tạo thì đánh dấu các truy vấn sau đó bị chặn, không kết luận lỗi compiler cho từng câu.
3. Một luồng chỉ đạt khi mọi bước bắt buộc đạt. Báo số luồng đạt trên tổng luồng theo từng driver, sau đó tỷ trọng theo tần suất thực nếu có. Luồng quan trọng trượt phải hiện riêng. Từng tỷ lệ đều gắn với phiên bản, schema, quyền, collation và lựa chọn phiên.
4. Với câu không có thứ tự, so đa tập gồm cả số lần lặp. Khi ORDER BY có khóa trùng, so nhóm đồng hạng hoặc bổ sung khóa duy nhất ngay trong truy vấn chuẩn. Lưu riêng khác biệt do chính sách được duyệt. Chưa có SQL Server đối chứng thì ghi rõ chỉ kiểm kết quả theo fixture.
5. Tách tải khỏi tương thích. Chỉ đo hiệu năng của một luồng sau khi đầu ra đúng. Giữ các ca an toàn, giới hạn hàng, lỗi muộn, ATTENTION, backpressure, quyền và cách ly phiên như điều kiện hồi quy bắt buộc.
