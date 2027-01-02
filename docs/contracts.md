# Hợp đồng tích hợp Rust

**Mục tiêu của bốn luồng.** A, B và C dùng các ví dụ này để chạy độc lập. D giữ mẫu chuẩn và kiểm tra khi ghép. Bảng mô tả trách nhiệm logic. Các kiểu Rust thực tế và quy tắc phối hợp nằm ngay bên dưới. Hợp đồng v0.4 giữ kênh hàng và trạng thái hoàn thành riêng của v0.3. Bổ sung quy tắc cho hủy lệnh, kết nối an toàn và lọc theo khoảng. Ánh xạ mặc định là `customers-v1`.

**v0.5 · CHG-004.** [G6](g6/workload.md) thêm TOP tham số cho RPC đọc Customers. Vẫn dùng cấu trúc QueryPlan, đường truyền, quyền đọc và giới hạn mỗi phản hồi của v0.4. [G5 trên main](https://github.com/OrgGem/posql/commit/316658d64fc55ce024c7e118ed583d2226f46cd1) chỉ nhận TOP hằng.

## v0.17 · CHG-017

**[G9.10](g9.10.md) · format 10 đã ghép** · [ADR 0016](decisions/0016-g910.md) · [Điều phối](coordination.md#chg-017). Chỉ bật khi chọn catalog mới. Giữ các profile cũ, trần 32 tham số dữ liệu RPC typed và 32 slot PG.

| Biên | Giá trị và điều kiện kiểm |
|---|---|
| A → B | int hoặc nvarchar(n) có kiểu khai báo và giá trị nguyên gốc. Không xem mọi chuỗi là mảng. Phân biệt NULL trên dây, chuỗi rỗng, [] và [null] |
| D → B/C | ReadProof và RelationPlan phân biệt IN rời, IN mảng và EXISTS có bù NULL. Ghi cả toán tử, vai trò slot, nguồn tham chiếu và nullable. Cây không chứa SQL hay dữ liệu |
| B → C | IN rời đến 32 phần tử, JSON tối đa hai lần gọi, mỗi mảng đến 256 int32 hoặc null. Cùng tên cùng vai trò dùng lại slot, hai tên khác nhau giữ riêng. Một SELECT tham số hóa |
| C → A | C kiểm độc lập trước BEGIN, xác minh nguồn và quyền dưới khóa cả khi cache nóng. Dùng int4[] nội bộ. Kết quả vẫn là scalar theo ordinal, LEFT JOIN giữ nullable |
| A/C → D | Phân biệt lỗi provider chưa gửi, 50001 trước executor, lỗi muộn 50002, ACK hủy và kết quả đúng. [Ma trận và cách tính](g9.10/acceptance.md#cách-tính-kết-quả) tách các nhóm |

B và C thống nhất [cờ nullable của điều kiện](decisions/0016-g910.md#cờ-nullable-của-bộ-lọc) độc lập với metadata kết quả. [Ngân sách 32 slot](decisions/0016-g910.md#ngân-sách-slot-trên-cả-câu) tính cho toàn SELECT, kể cả hằng 1 trong EXISTS.

## v0.16 · CHG-016

**[G9.9](g9.9.md) · format 9 trên `4d7da84`** · [ADR 0015](decisions/0015-g99.md) · [Điều phối](coordination.md#chg-016). Giữ định dạng cũ và profile mặc định. Nhánh mới nhận một SELECT phẳng chỉ đọc.

| Biên | Hợp đồng cần kiểm |
|---|---|
| A → B | Tên, kiểu, giá trị RPC và vị trí sau giải mã. Ngày, số nguyên, decimal giữ độ chính xác và NULL. Không suy kiểu từ giá trị |
| D → A/B/C | `ReadProof` và `RelationPlan` mang ID nút, toán tử, kiểu, nullable, nguồn và slot. Cờ `expression_read` giữ đường xử lý cả khi chỉ WHERE có phép mới. Thiếu cây kiểm chứng bị từ chối trước BEGIN. Không lưu đoạn SQL trong cây |
| B → C | Một câu PG tham số hóa, mọi nguồn ẩn, khóa sắp xếp và đường FK. Slot theo lần gặp trong cây T-SQL. DATEDIFF giữ thứ tự a,b khi phát b−a. Mỗi lần xuất hiện hằng tạo một slot riêng |
| C → A | Cột trực tiếp có OID/attnum, cột tính có nguồn rỗng và đúng typmod khi là decimal. R69 trả (25,4), T99.04 trả (23,2). Bù NULL trước khi tính COALESCE. Kiểm cả tập rỗng |
| A/C → D | Lỗi cú pháp ngoài miền 50001 trước executor, truy vấn tốt kế tiếp vẫn chạy. Vượt trần khi truyền trả 50002 và đóng phiên. Khi hủy, ghép đúng ACK sau flush với token trên dây và sự kiện dọn PG theo mã yêu cầu |

## v0.15 · CHG-015

**[G9.8](g9.8.md) cho format 8** · [ADR 0014](decisions/0014-g98.md) · [Điều phối](coordination.md#chg-015). Không đổi hai profile tĩnh hoặc hành vi format 1–7.

| Biên | Điều cần xác minh |
|---|---|
| A → B | Một SELECT, tên, kiểu và giá trị tham số gốc. R59 dùng `@floor → $1` rồi `@n → $2` theo vị trí trong SQL, kể cả khi RPC đổi thứ tự khai báo. R62 có một tham số RPC và một hằng TOP |
| D → A/B/C | `BlockPlan` với tham chiếu nguồn theo khối, slot theo câu, ordinal theo đầu ra. Mọi origin mới phải đi kèm mô tả khối và ngược lại. Không trộn chứng cứ cũ với mới |
| B → C | Một SQL tham số hóa, phụ thuộc kể cả cột ẩn, hướng FK, PK đủ xác định thứ tự, vị trí lọc, ranh giới từng trang và kiểu đầu ra sau bù NULL. Từ chối 50001 trước PG nếu không phân giải được |
| C → A | Kiểm nguồn dưới khóa dù rỗng hay cache nóng. Schema và hàng theo vị trí, giữ nhãn lặp. Đếm con theo cha, trần áp dụng trên hàng cuối. Lỗi muộn 50002 phải hủy toàn kết quả và đóng phiên |
| A/C → D | Đối chiếu [hàng và đối tượng](g9.8/acceptance.md#hàng-đối-tượng-và-metadata) ở hai ranh giới riêng. Hàng bù NULL không tạo entity con. Một tập kết quả, không truy vấn bổ sung |

## v0.14 · CHG-014

**[G9.7 đã ghép trong lab](g9.7/results.md).** [ADR 0013](decisions/0013-g97.md) · [Điều phối](coordination.md#chg-014). Chỉ áp dụng khi chọn format 7. Hai profile tĩnh và các format 1–6 giữ hợp đồng cũ.

- A → B chuyển nguyên tên, kiểu, giá trị của SQLBatch hoặc RPC. Giữ khác biệt giữa không có tham số, NULL và chuỗi rỗng. A không giải mã nghĩa của LIKE hay tự rút gọn danh sách.
- D → A/B/C giao `CatalogPlan.read: Option<ReadProof>`, các nút có kiểu, nguồn, vai trò slot và miền trang. `None` cho đường cũ. Khi có chứng cứ, dùng một `relation`, không trộn `join` hoặc `scoped`. Trang chỉ có một bản mô tả trong `page`.
- B → C chuyển SQL đã tham số hóa và kế hoạch đã phân giải với mọi phụ thuộc ẩn. B giải mã ký tự thoát trong giá trị bind dành cho tiền tố. Từ chối không đủ chứng minh trước executor bằng 50001. C kiểm lại hình dạng, kiểu, quyền và khóa kể cả khi kết quả rỗng hoặc dùng statement đã chuẩn bị.
- C → A trả một schema, các hàng và trạng thái cuối. Một hàng bit false, số đếm 0, một ô NULL và tập rỗng có nghĩa khác nhau. Lỗi muộn 50002 yêu cầu bỏ kết quả và đóng phiên theo hợp đồng cũ. D kiểm [từng ca và quy trình](g9.7/acceptance.md) bằng TLS.

- Với CASE, tham số RPC nằm ở nhánh kết quả luôn có thể NULL. Hằng int được bind riêng và không NULL. Cùng câu, khai báo và catalog phải giữ nguyên metadata khi đổi giá trị tham số. C kiểm vai trò cả khi cache trúng.

## v0.13 · CHG-013

**[Đã kiểm G9.6 trong lab](g9.6/results.md)** · [ADR 0012](decisions/0012-g96.md) · [Điều phối](coordination.md#chg-013). Chỉ áp dụng khi triển khai catalog format 6. Giữ [v0.12](#v012--chg-012) cho format 5.

- A → B giao bind int theo tên, gồm cả NULL để kiểm lỗi. B kiểm từng vai trò của slot, không suy tên khác dựa vào giá trị. `@p` có thể cùng lúc là OFFSET và FETCH. Lỗi biên trả 50001 trước PG.
- D → B/C giao `CatalogPlan.page: Option<PageSpec>` chứa miền truy vấn, cặp cột theo occurrence, chiều sắp xếp, chỉ số slot TOP hoặc OFFSET/FETCH và thông tin khóa nhóm. Không chứa AST hay fragment T-SQL. Xem [bất biến](decisions/0012-g96.md#hợp-đồng-dữ-liệu-giữa-d-b-và-c).
- B → C giao đúng một trong relation hoặc scoped trên đường mới. C kiểm chứng cứ về khóa theo loại, quyền nguồn ẩn, schema và nguồn cột. Ví dụ [R38.02](g9.6/linq.md) dùng một int 2, hai vai trò và đuôi `LIMIT $1 OFFSET $1`. Đơn 101 vẫn còn hai cặp dòng và thanh toán sau khi bỏ hai hàng đầu.
- C → A trả đúng cột chiếu và trạng thái cuối. Đụng giới hạn thực thi vẫn dùng 50002, không thay bằng trang ngắn thành công. D kiểm thứ tự, giá trị, NULL, số hàng và dọn theo [APP-96](g9.6/acceptance.md#ma-trận-cần-đạt).

## v0.12 · CHG-012

**Đã kiểm trong [lab G9.5](g9.5/results.md)**, chỉ khi chọn format 5. Hợp đồng đang chạy của format 4 vẫn là [v0.11](#v011--chg-011). [Quyết định](decisions/0011-g95.md) · [Điểm bàn giao](coordination.md#chg-012) · [Đối chiếu metadata và slot](g9.5/acceptance.md#metadata-và-tham-số).

| Biên | Điều kiện trước khi ghép |
|---|---|
| A → B | Một SQLBatch hoặc RPC đã giải mã, một tập bind có kiểu kể cả NULL, snapshot bất biến. Không phát sinh lệnh cho từng dòng ngoài |
| D → A/B/C | `ScopedPlan` phân biệt SELECT cha, tương quan, IN, scalar, CTE và nguồn từng cột. Loại trừ đồng thời `join` hoặc `relation`. Lệnh phẳng giữ dạng của G9.4 |
| B → C | Một SQL có bind, thứ tự slot toàn câu, nguồn vật lý có thứ tự, cạnh FK, phụ thuộc và nguồn đầu ra. Không chuyển AST thô. C kiểm độc lập cả nguồn không trả hàng |
| C → A | Một schema cuối đã xác minh. COUNT int có cờ nullable, MAX và scalar rỗng có thể NULL. Không tự chọn một hàng khi scalar trả nhiều. Chỉ giới hạn trên kết quả cuối |
| A/C → D | 50001 khi từ chối lệnh đủ khung trước PG. 50002 cho lỗi thực thi gồm cardinality và tràn kết quả. Ghi riêng trạng thái ATTENTION, rollback, đóng phiên và tài nguyên còn lại |

## v0.11 · CHG-011

**Áp dụng từ [G9.4](g9.4/results.md) với catalog format 4.** Giữ v0.10 với binary G9.3. [ADR 0010](decisions/0010-g94.md) · [Sáu bảng](g9.4/fixture.md) · [Điểm bàn giao](coordination.md#chg-011) · [Kiểm giao diện](g9.4/acceptance.md#metadata-và-tham-số).

| Biên tích hợp | Hợp đồng trong lab |
|---|---|
| A → B | Một SQLBatch hoặc RPC mỗi yêu cầu. RPC gắn kiểu cho cả NULL, bind lặp tên trong SQL chỉ khai báo một lần. Format 4 nhận kiểu và NOCOUNT của format 3. Khai báo sai hoặc phép ngoài phạm vi trả 50001 nếu khung hợp lệ |
| D → A/B/C | Core dùng cấu trúc Rust và kiểm tra hình dạng khi thực thi, ID từng occurrence, cặp cột đã xác minh, danh sách nguồn và phép tính của mỗi đầu ra, chữ ký tham số, snapshot và epoch. D khóa constructor trước khi các luồng mở đường chạy |
| B → C | Chỉ SQL có bind do compiler phát. Giữ nguồn cả hai nhánh, số lần xuất hiện theo logic, thứ tự và kiểu slot kể cả hằng. Không đẩy giới hạn bảo vệ kết quả xuống đầu vào. Không mở thêm ngữ pháp ở format 1–3 |
| B/C → A | Xác minh RowDescription và quyền trước metadata dù rỗng. Chốt nhãn, NULL, độ rộng, precision và scale theo [bảng từng mã](g9.4/acceptance.md#metadata-và-tham-số). Lỗi thực thi trả 50002, không kết thúc thành công khi chỉ trả được một phần |
| A/C → D | Một luồng hàng cuối cùng, trần 1.000 hàng và 1 MiB ROW. Giao trạng thái hoàn thành, hủy, dọn khóa và kết nối. Không ghi SQL thực hoặc dữ liệu nhạy cảm vào log |

## v0.10 · CHG-010

**Đã kiểm trong lab trên `b439cd3`.** [G9.3](g9.3.md) thêm lựa chọn TOML format 3 cho `catalog-v1`. Theo [ADR 0009](decisions/0009-g93.md), giữ thông tin độ dài, precision, scale và khả năng NULL từ khai báo RPC đến metadata kết quả. `QueryPlan` ghi chữ ký từng slot, nguồn biểu thức và cột phụ thuộc, kể cả khi chỉ dùng để lọc. PostgreSQL phải xác minh kiểu và miền dữ liệu trước khi đọc. Chỉ bật từng họ kiểu theo [CHG-010](coordination.md#chg-010) sau khi kiểm trên cả ba client. [v0.9](#v09--chg-009) vẫn là hợp đồng của G9.2. Đổi phiên bản format cần khởi động lại.

| Giao diện | Hành vi đã kiểm trên format 3 |
|---|---|
| [Core](../crates/posql-core/src/types.rs) và [TDS](streams/a-tds.md#bàn-giao-g93) | `TypeSpec` dùng lại enum `Kind`. `TypedValue` mang cả kiểu của NULL. Tối đa 32 tham số. Kiểm TYPE_INFO, độ dài, p, s và miền trước khi gọi compiler. Nhận `SET NOCOUNT ON/OFF` ở SQLBatch riêng |
| [Catalog và compiler](streams/b-compiler.md#bàn-giao-g93) | Một bảng cho biểu thức mới, tối đa 16 phần tử IN, 32 slot gồm hằng, 32 cột, 128 nút biểu thức và độ sâu 16. Giữ riêng phép JOIN hai bảng R06. `OutputOrigin::Computed` giữ nguồn theo ID và slot. Metadata phải sẵn sàng dù không có hàng |
| [PostgreSQL](streams/c-postgres.md#bàn-giao-g93) | Kiểm UTF-8 lúc kết nối, xác minh ràng buộc theo [mẫu PG 17.12](../crates/posql-postgres/src/domains.rs) và chữ ký cache theo kiểu cùng epoch. Dùng kế hoạch chung trong giao dịch một bảng có bind để giữ ngữ nghĩa CASE |
| [Ứng dụng](g9.3/runbook.md) | Sai cú pháp hoặc bind trả 50001 trước executor nếu khung hợp lệ. Lỗi khi thực thi, quá 1.000 hàng hoặc quá 1 MiB dữ liệu ROW trả 50002. Bỏ kết quả dở, kết nối lại. [Ma trận](g9.3/results.md) tách ca đọc đúng khỏi ca lỗi phải từ chối |

## v0.9 · CHG-009

[ADR 0008](decisions/0008-g92.md) · [Dữ liệu lab](g9.2/cases.json) · [Cách vận hành](g9.2/runbook.md) · [Đối chiếu](g9.2/results.md). Hồ sơ `catalog-v1` chọn rõ [format 2](../crates/posql-catalog/src/lab-v2.toml). Giới hạn v0.8 còn hiệu lực nếu không ghi thay đổi dưới đây.

| Giao diện | Quy tắc kiểm được |
|---|---|
| A → B | SQLBatch hoặc RPC `sp_executesql`. `BindValue` giữ kiểu cả khi NULL. Chấp nhận int và NVARCHAR(1..4000) theo đơn vị UTF-16. Phân biệt độ dài khai báo, giới hạn trên dây và độ dài thực. Dữ liệu chuỗi PLP, sai UTF-16, U+0000, vượt cỡ, sai kiểu hoặc sai hình dạng lệnh bị chặn trước PG |
| B → C | Chỉ dùng ID từ snapshot hiện hành và giá trị bind. `CatalogPlan` mang epoch, hai nguồn khi có JOIN, nguồn từng cột và tham số có kiểu. Hằng dữ liệu không trở thành SQL tự do. C kiểm trong giao dịch chỉ đọc, khóa theo tên vật lý, xác minh OID, cột, quyền, FK hợp lệ và dùng statement đúng khóa cache |
| R04 | `project` chỉ cho chiếu chuỗi. `eq_cs_as_space` cho phép `=` với tham số và `IS [NOT] NULL`. PG so TEXT với collation C sau khi bỏ U+0020 ở cuối hai vế. Phân biệt hoa thường, dấu và Unicode tổ hợp, không cắt ngắn khi chiếu. Chưa có `LIKE` hoặc sắp chuỗi |
| R05 | Một `COUNT(*)` trên một bảng, có thể lọc. Trả một hàng int, metadata nullable, nhãn rỗng khi thiếu alias. Giới hạn 1.000 hàng áp cho đầu ra. Tràn int trả 50002 trong lab. Chưa đối chiếu số lỗi SQL Server |
| R06 | Hai bảng có bí danh, một INNER hoặc LEFT JOIN theo FK int bên trái đến PK đơn bên phải đã duyệt. Bộ lọc và sắp xếp dùng int bên trái. Không phân trang trên JOIN. Các cột bên phải của LEFT JOIN đều nullable. BIT bắt buộc dùng `0x32`, BIT nullable dùng `0x68` với độ dài, kể cả khi tập rỗng. BIT bắt buộc cũng đổi mã trên format 1 |
| C → A | Khi PG mất hợp đồng, lệnh liên quan báo 50002 và đóng phiên, readiness 503. Lỗi muộn buộc bỏ hàng dở. Mọi SQL ngoài tập được phép trả 50001 khi thông điệp hợp lệ, không thử lại bằng compiler khác |
| Vòng đời | `POSQL_CATALOG_RELOAD=1` mở SIGHUP trên Unix cho format 2. Digest không đổi giữ phiên sau khi kiểm PG. Chỉ sau COMMIT thành công mới đổi snapshot, tăng epoch và rút phiên cũ. Thay đổi không tương thích yêu cầu khởi động lại có kiểm soát. Lịch sử tên đã bỏ chỉ tích lũy trong tiến trình. D phải đối chiếu lịch sử cấu hình trong Git khi khởi động lại |

## v0.8 · CHG-008

Hồ sơ `catalog-v1` của [G9.1](g9/results.md) được chọn riêng. [Cách chạy](g9/runbook.md) · [Catalog](decisions/0006-catalog.md) · [Kế hoạch truy vấn](decisions/0007-resolved-plan.md) · [Quy tắc phối hợp](coordination.md#chg-008). Hai hồ sơ cũ tiếp tục v0.7.1.

| Bên giao | Bên nhận | Dữ liệu và bất biến |
|---|---|---|
| Server | B/C | Một `Arc<CatalogSnapshot>` đã xác minh lúc khởi động, cố định trong tiến trình. B nhận snapshot theo tham chiếu. Vai trò và quyền thuộc cấu hình |
| A | B | SQLBatch hoặc RPC `sp_executesql`, tối đa 32 bind int có thể NULL. Tách riêng trước compiler lệnh SET khởi tạo đã duyệt của Tedious, duy nhất ở batch đầu |
| B | C | `QueryPlan` với `Source::Catalog { table_id, digest }`. Một nguồn đã duyệt, SQL phát từ `ResolvedPlan` và vị trí bind int4 theo lần xuất hiện. Không chuyển AST thô |
| C | A | Đối chiếu quyền, OID, PK, kiểu, độ dài, nullability, collation và nguồn cột trước khi gửi. Giao dịch READ COMMITTED READ ONLY. Giữ giới hạn, hủy và rollback của v0.7.1 |
| B/C | D | Metadata trước hàng đầu, kể cả khi rỗng. Trả 50001 với lệnh không hỗ trợ, 50002 nếu ánh xạ PG không hợp lệ. Tệp bằng chứng không chứa chuỗi kết nối |

## v0.7.1 · CHG-007

**Áp dụng cho bản ghép [G8.1](g8.1.md).** [CHG-007](coordination.md#chg-007) được khóa theo kế hoạch `d601ffd`. Duy trì mọi hành vi v0.7 khác, gồm lỗi, giới hạn, thời gian dọn và kiểu dữ liệu.

| Mã | Thay đổi so với v0.7 | Điều vẫn phải giữ |
|---|---|---|
| ORD-08 · V2 | [Customers](g8.1/limits.md) thiếu TOP hoặc TOP hằng > 1.000 có LIMIT 1001 sau kiểm tính hợp lệ. D định nghĩa `posql_core::MAX_ROWS: usize = 1_000`, B dẫn xuất cỡ trang và C kiểm độc lập | Cả hai hồ sơ. TOP tường minh vẫn kiểm khóa, TOP tham số và Sales giữ nguyên. Vượt trần báo 50002 sau tối đa 1.000 hàng, dừng phiên, không xác nhận trang |
| ADM-08 · V1 | Khi P ≥ 3 và I < P, nếu chỉ còn một chỗ P thì ưu tiên IP chưa giữ lượt P. Bổ sung bộ đếm lý do riêng | Thời hạn, thứ tự từ chối trước đó, P và S tách biệt. Chỗ dành riêng còn trống vẫn tính vào sức chứa chung của readiness |
| PEER-08 · V4 | Thành công giữ số lỗi trong cửa sổ. Kiểm lại thời gian tạm dừng trước xác thực và khi chuyển P sang S | Không cộng lỗi lần hai, không cắt phiên S cũ, không đổi trần lịch sử, cửa sổ 60 giây và các mặc định |
| LOG-81 · V3 | [Bộ ghi sự kiện](g8.1/operations.md) có giới hạn, không chờ, số liệu riêng khi mất log | Đếm truy vấn, phiên, lỗi và hủy độc lập. Giữ định dạng profile và tính đầy đủ khi đo chẩn đoán |
| TLS-81 · V5 | Xác nhận chính sách TLS 1.2 có forward secrecy phía TDS trên binary và cả hai image | Không thay xác minh danh tính hai chặng, hủy qua PG, phiên bản TDS hay client |

**Cách đọc số liệu sau review `6655f71`.** Trước đây `posql_login_failures_total` gộp mọi 18456. Trong v0.7.1, một LOGIN7 bị từ chối do IP đang tạm dừng chỉ tăng `posql_login_cooldown_rejected_total`. Phản hồi 18456 và thời hạn tạm dừng giữ nguyên. [Quy tắc vận hành](g8.1/operations.md#đọc-số-liệu-sau-review) phân biệt lỗi đăng nhập, từ chối theo chính sách và lỗi I/O.

[Hồ sơ bằng chứng](g8.1/acceptance.md) bổ sung băm từng mẫu, cờ NOCOUNT lúc quay lui và các ca CI. Hành vi thông thường vẫn theo hợp đồng bên dưới.

## v0.7 · CHG-006

**Đã kiểm trên [ứng viên b5d0933](g8/results.md).** Giữ v0.6 làm mốc lab do PERF-08. [G8](g8.md) giữ kiểu Rust của `posql-core`, ánh xạ, cú pháp, TDS và quyền đọc v0.6. Thay đổi tác động đến thời điểm cấp chỗ, cách đọc số liệu vận hành và SQL PostgreSQL nội bộ. Ví dụ v0.6 và các báo cáo G6/G7 bên dưới vẫn mô tả phiên bản đã kiểm.

| Giao diện | G7 | G8 và người kiểm |
|---|---|---|
| TCP → TDS → PG | Lấy chỗ phiên tại accept | A giữ P và hạn mức IP, mặc định 32 toàn tiến trình và tối đa 16 mỗi IP. PRELOGIN đủ trong 3 giây, tổng 10 giây. Sau LOGIN7 hợp lệ mới chuyển sang S trước PG. C và D đếm số lần mở PG |
| Lỗi và vận hành | Có thể đóng TCP ngay khi hết chỗ phiên | Hết P, hạn mức nguồn hoặc đang tạm dừng thì đóng sớm. Khi S đầy và đã xác thực, trả 50002 nếu còn thời gian và đường ghi an toàn. D đối chiếu 18456, 50002 và các bộ đếm riêng theo [ADM/PEER/LIFE](g8/admission.md) |
| HTTP | Phiên đang bắt tay cũng nằm trong `posql_sessions_active` | Gauge này chỉ đếm S, gồm cả lúc mở PG. Xem thêm `posql_preauth_active`. Readiness cần còn cả P và S trước và sau probe, không rút phiên. D cập nhật cách đọc dashboard cùng phiên bản |
| B → C | `customer_id ASC NULLS FIRST`, `customer_id DESC NULLS LAST` và `o.order_id ASC NULLS FIRST` | [ORD-08](g8/order-by.md) chỉ bỏ chỉ định vị trí NULL ở các khóa này. Giữ vị trí NULL của SortKey và toàn bộ bind. C xác minh PK đơn NOT NULL từng trang và đồng bộ SQL trực tiếp |
| Kiểm chứng | Hợp đồng hiện hành đã đạt G7 | C và D đối chiếu [dữ liệu, cây PG](g8/plans.md) cùng [phép đo qua client](g8/benchmark.md). Sai điều kiện thì dừng và áp dụng [BACK-08](g8/acceptance.md) |

Xem [vận hành](../deploy/README.md) và [hợp đồng cũ](https://github.com/OrgGem/posql/blob/11a41134e0aed00b19d4de41fc2f0f4116603788/docs/contracts.md) khi quay về G7.

## v0.6 · CHG-005

**Đã ghép tại `519a6cc`.** [G7](g7.md) mở hồ sơ `sales-v2` cho các [mẫu S/J/K](g7/workload.md). Hành vi mặc định giữ v0.5. Khi nâng phiên bản, build lại cả năm crate do các kiểu tại [posql-core](../crates/posql-core/src/lib.rs) đã đổi. D giữ kiểu core theo [quy tắc thay đổi](coordination.md).

**Bất biến khi tối ưu tại `f31d5a7`.** Phiên chỉ có một yêu cầu đang thực thi. Nhóm nhận từ kênh tối đa tám hàng, không đợi đủ nhóm. Không đọc PG trong khi ghi nhóm hiện tại. Phải kiểm lại catalog ở mỗi trang và đợi cả khóa lẫn quyền trước SELECT. Nếu bỏ dở giao dịch, hoàn tất rollback trước yêu cầu tiếp theo hoặc loại phiên nếu dọn thất bại. Không thay đổi byte TDS, cú pháp, hạn mức bộ nhớ hoặc quyền. Xem [kiến trúc](architecture.md).

### Phân loại và quyền sở hữu

| Giao diện | Thay đổi đã ghép | Bất biến |
|---|---|---|
| D → A/B/C | `SqlProfile` gồm CustomersV1 mặc định và SalesV2, chọn bằng `POSQL_SQL_PROFILE` khi khởi động | Không đổi theo lệnh client. Không dùng lại biến đo thời gian `POSQL_PROFILE` |
| A → B | Gửi hồ sơ, SQLBatch/RPC, SQL và tham số đã giải mã | Giữ giới hạn byte, 256 token có nghĩa và độ sâu parser 16. Một yêu cầu, một câu lệnh |
| B → A | `Command::Session` với Version, DatabaseName hoặc SetNoCount(bool). `Command::Query(QueryPlan)` dành cho dữ liệu | Chỉ lệnh S của SalesV2 được xử lý tại gateway. A giữ cờ của phiên, B không giữ trạng thái qua yêu cầu |
| B → C qua A | Thay `reads_customers` bằng `Source` hữu hạn. Giữ SQL, mapping_version, thứ tự cột và `Vec<Option<i32>>` cho bind | Từ chối nguồn và phiên bản không khớp trước khi thực thi. C không suy ra quyền từ chuỗi SQL |
| C → A | Thêm `Kind::Bit` và `Value::Bit(bool)`. NULL vẫn là `Value::Null`. Giữ nguyên đường trả hàng và tín hiệu hoàn tất | Kiểm đủ cột và kiểu trước khi phát hàng, chỉ kết thúc thành công nếu số hàng thực khớp và giao dịch thành công |

### Nguồn được phép

| Source | mapping_version | Hồ sơ | C phải kiểm tra |
|---|---|---|---|
| NoTable | customers-v1 | Cả hai | SELECT không bảng hợp lệ của G6. [ADR 0017](decisions/0017-static-select.md) giữ riêng một statement theo kết nối, khóa bằng SQL nguyên vẹn đến 8 KiB, nguồn, mapping và kiểu tham số. Không đẩy SELECT bảng ra khỏi cache |
| Customers | customers-v1 | Cả hai | Chỉ Customers theo G6, kể cả khi chạy trong SalesV2 |
| CustomersOrders | sales-v2 | Chỉ SalesV2 | Khóa ONLY Customers rồi ONLY Orders trong cùng giao dịch READ ONLY. Kiểm quyền, schema, PK và OID của cả hai trước SELECT |

Lệnh S không tạo QueryPlan. Kiểm tra readiness dùng đúng role và TLS của backend. Probe của SalesV2 phải xác minh cả hai bảng ngay cả khi chưa có lệnh JOIN. Mất đối tượng bắt buộc trả 503 trên `/ready`, giữ `/live` khi tiến trình còn hoạt động. Không tự chuyển hồ sơ.

- B chỉ phát tên PG hằng đã ánh xạ. Cả hai bảng đọc qua ONLY. Mọi bind dữ liệu là int4, TOP được đánh số trước WHERE. K dùng `count(*)::integer`, J dùng `COALESCE(c.sort_key, 0)` và bool nullable. Trả đúng [metadata](g7/workload.md) kể cả tập rỗng.
- C lấy OID hiện hành bằng tra cứu tên trong từng giao dịch sau khi khóa, kiểm role, quyền và cột như G6 cho từng bảng. Một statement catalog theo nguồn và tối đa một SELECT bảng có SQL dài không quá 8 KiB được giữ lại. Khóa cache gồm nguồn, phiên bản, danh sách OID theo thứ tự, SQL và kiểu bind. Không giữ giá trị, hàng hay kết luận về quyền. Khi đổi nguồn phải chọn đúng statement catalog. Bỏ cache khi lỗi backend hoặc hủy.
- A giữ trần gói 4.096 byte, kênh 8 hàng, số cột ≤ 32. C tính tối đa 2 byte cho giá trị BITN trong ngân sách, vẫn giới hạn 1.000 hàng và 1 MiB ước tính mỗi kết quả. Không tăng giới hạn khi COUNT đọc nhiều hàng nguồn.

### Trạng thái và lỗi TDS

| Trường hợp | Hành vi G7 |
|---|---|
| Đăng nhập thành công | NOCOUNT mặc định OFF. Giữ TLS, một kết nối PG một phiên, không MARS. Đóng phiên thì hủy trạng thái |
| S1, S2 | Một COLMETADATA, một ROW, một DONE theo cờ hiện tại. SQLBatch đơn, không gọi executor |
| S3, S4 | Cập nhật cờ chỉ sau khi kiểm tra toàn câu. Một DONE không COUNT, số hàng 0, không cột, không result set |
| NOCOUNT OFF | Phản hồi SELECT cũ khớp byte G6. SQLBatch dùng DONE với COUNT. RPC dùng DONEINPROC với MORE và COUNT, RETURNSTATUS 0, DONEPROC |
| NOCOUNT ON | Theo phạm vi PoSQL, giữ chuỗi token kết thúc và MORE, bỏ cờ COUNT, trường số hàng bằng 0. Không bỏ dữ liệu, không thay kiểm tra số hàng nội bộ. Đã thử với SqlClient trong lab. Phạm vi không bao gồm procedure nghiệp vụ |
| Ngoài tập cho phép | Yêu cầu có khung hợp lệ nhưng câu hoặc bind sai trả 50001, không liên hệ PG, không đổi NOCOUNT. Khung hỏng, đăng nhập sai và ATTENTION theo chính sách hiện có |
| Lỗi PG hoặc vượt giới hạn | 50002 và đóng phiên khi còn gửi được lỗi an toàn. Nếu đang dở gói thì đóng, không báo thành công. Hủy theo CAN-07, tuyệt đối không chốt trang dở |

D giữ `queries_started_total` và `rows_total` cho đường dữ liệu. Lệnh S thành công tăng riêng `posql_session_commands_total` một lần, không tăng số truy vấn dữ liệu, số hàng dữ liệu hay histogram thời gian executor. Câu bị từ chối tăng `queries_rejected_total`. Giữ chẩn đoán theo tên loại cố định, không gắn nhãn bằng SQL, ID phiên, tên đăng nhập hoặc giá trị bind. Xem [bài đo và tổng kỳ vọng](g7/benchmark.md).

## Hồ sơ kết nối tham chiếu

- Microsoft.Data.SqlClient 6.1.8 cho PoC. TDS 7.4, SQL Authentication, TCP 1433. Client thử nghiệm bật `Encrypt=True` và `TrustServerCertificate=False`, tắt `MultipleActiveResultSets` và `Pooling`. Dùng một kết nối tokio-postgres cho mỗi phiên, không dùng pool. Không dùng `Encrypt=Strict` vì chế độ đó cần TDS 8.0.
- Phản hồi tùy chọn PRELOGIN dùng gói `0x04`. Trong khi bắt tay TLS, gateway bọc dữ liệu TLS trong gói PRELOGIN `0x12`. Sau bắt tay, TLS chở các gói TDS thông thường.
- Hai đối số đầu của `sp_executesql` có thể để trống tên hoặc mang tên `stmt` và `params` theo đúng vị trí, có thể có một dấu `@` ở đầu. Các tham số dữ liệu như `@P1` vẫn cần `@` và phải khớp khai báo kiểu int.
- Một account thử nghiệm được cấp quyền đọc trên database logic `Sales`. Mapping mẫu `dbo.Customers` → `public.customers`. Chỉ cho phép tên đã ánh xạ duy nhất. Khóa phiên bản mapping suốt phiên, kiểm tra lại khi schema thay đổi.
- Bộ thử ban đầu dùng SQLBatch hoặc RPC `sp_executesql` với khai báo kiểu tường minh. Chỉ một statement và một result set. Không cho phép lệnh ghi. Nếu driver tự gửi lệnh khởi tạo, A0 phải ghi lại loại lệnh đã lọc và cùng B/D quyết định hỗ trợ hay trả lỗi.

## Dữ liệu giữa bốn luồng

| Hợp đồng | Bên tạo → bên nhận | Trường bắt buộc và bất biến |
|---|---|---|
| SessionContext | A → B, C | sessionId, database logic, quyền hiệu lực, cờ phiên, mappingVersion. Ảnh chụp bất biến theo request |
| CatalogSnapshot | C → B | mappingVersion, tên logic, tên PG đầy đủ, kiểu vật lý, kiểu T-SQL, độ dài và nullability. Chỉ chứa đối tượng được cấp quyền |
| QueryRequest | A → B | requestId, session, loại SQLBatch/RPC, statement, tham số có tên/kiểu/giá trị tách riêng, deadline. A giữ tín hiệu hủy xuyên suốt |
| QueryPlan | B → A → C | SQL PG, vị trí bind và tên nguồn, kiểu đích, cột theo thứ tự gồm nhãn/kiểu logic/kiểu vật lý, mappingVersion. Giá trị lấy từ request gốc |
| ResultEvent | C → A | Schema đúng một lần trước hàng đầu, 0..n Row, kết thúc bằng Complete hoặc Fault. Lỗi sớm có thể chỉ trả Fault |
| GatewayError | A, B, C → A | mã ổn định, giai đoạn, thông điệp an toàn, vị trí nếu có, cần đóng phiên hay không. A chuyển sang lỗi TDS theo ngữ cảnh |
| CaseResult | D thu từ mọi luồng | caseId, revision, phiên bản hợp đồng và môi trường, loại bằng chứng, kỳ vọng, kết quả, liên kết log đã lọc |

Không để sqlparser, token TDS hay đối tượng tokio-postgres xuất hiện trong kiểu chia sẻ. Chỉ truyền tham chiếu dữ liệu trong cùng tiến trình. JSON bên dưới là ví dụ cho fixture.

## Phạm vi hiện thực PoC trong Cargo workspace

- `posql-core` chứa mô hình có kiểu nhỏ nhất. `Column` gồm tên, `Kind::Int`, `Kind::NVarChar` hoặc `Kind::Bit` và cờ nullable. `Value` chứa `Int(i32)`, `Text(String)`, `Bit(bool)` hoặc `Null`. Độ dài logic Name là 50 đơn vị mã UTF-16.
- `posql-tds` nhận một SQLBatch hoặc RPC đơn, chuyển đến `posql-server` phần SQL và các cặp tên, giá trị int có thể NULL. Lời gọi RPC chỉ nhận sp_executesql có khai báo int khớp tham số.
- `posql-compiler` dùng `classify(profile, rpc, sql, params)` để trả Command. `compile(sql, params)` vẫn giữ tập truy vấn Customers. QueryPlan gồm `mapping_version`, `source`, `sql`, `params` theo vị trí bind và `columns` theo thứ tự đầu ra. `MAX_COLUMNS` giới hạn cả compiler và TDS ở 32 cột.
- `posql-postgres` chạy plan qua tokio-postgres. Từ chối nguồn, cấu hình và phiên bản không khớp bảng v0.6. Kiểm kiểu vật lý kể cả khi không có hàng. Với truy vấn bảng, kiểm các cột được ánh xạ và khóa chính dưới khóa ACCESS SHARE trong giao dịch chỉ đọc. Danh sách ánh xạ cố định ở compiler.
- `posql-server` điều phối và giữ phiên. C# chỉ dùng cho chương trình thử nghiệm độc lập trong `tests/clients/dotnet`. Hình dạng JSON dưới đây mô tả ngữ nghĩa, chưa yêu cầu tuần tự hóa dữ liệu giữa các crate.

### CHG-004 · Phân trang theo khóa

- A chuyển tham số RPC cho B. B nhận `TOP (@take)` với một tên tham số int không NULL từ 0 đến 1.000 và duy nhất khóa Id trong ORDER BY. Số 0 trả metadata và kết quả rỗng. Không cho phép biểu thức tính cỡ, PERCENT, WITH TIES hoặc OFFSET. Giữ nhánh TOP hằng G5.
- B đăng ký bind TOP đầu tiên, sau đó xử lý cột và WHERE. Ví dụ trang tiếp theo có `WHERE customer_id > $2::integer ORDER BY customer_id ASC LIMIT $1::integer`. Kiểm tra cả giá trị TOP mỗi lần. Ca ngoài phạm vi trả 50001 trước PG. C dùng lại statement theo phiên và bind giá trị mới, kiểm tra quyền và schema mỗi lần đọc.
- Client chọn cỡ dương, chốt mốc Id sau khi đọc và đóng thành công cả reader. Trang rỗng kết thúc lượt. Bỏ trang dở khi gặp lỗi hoặc hủy, đóng phiên theo quy tắc bên dưới. Mỗi trang là một truy vấn riêng. [ADR 0002](decisions/0002-pagination.md) ghi giới hạn nhất quán khi dữ liệu thay đổi.

### CHG-003 · Chẩn đoán nội bộ G5

A và D ghép `ResponseStats` trong `posql-tds` với `posql-server`. Trước đây vị trí ghi kiểu dùng `ResponseWriter<W>`. Nay dùng `ResponseWriter<'_, W>` vì writer có thể mượn bộ đếm đến khi kết thúc ghi. Cách gọi `ResponseWriter::new(output, rpc)` vẫn hợp lệ. Khi bật `POSQL_PROFILE=1`, A gắn `writer.profile(&mut stats)` trước khi ghi. C ghi khoảng thời gian theo phiên PG, không truyền kiểu của driver sang A. D chỉ ghép theo thứ tự khi có đúng một phiên và đã kiểm đủ số yêu cầu.

Không đổi hợp đồng dữ liệu v0.4, SQL, `QueryPlan`, kênh, cách kết thúc hay TDS trên mạng. Đối chiếu bằng TDS-05, CAN-05, PLAN-05 và ROW-05. Tắt biến môi trường để bỏ thu số liệu. Khi quay về G4, khôi phục đồng thời các crate từ cùng SHA theo BACK-05.

### CHG-002 · Phạm vi G4 trong lab

- **A → D.** Các trường `POSQL_USER` và `POSQL_PASSWORD` phải biểu diễn được trong LOGIN7, tối đa 128 đơn vị mã UTF-16 mỗi trường. Cấu hình vượt giới hạn bị từ chối trước khi mở listener.
- **B ↔ C.** Chỉ khóa và đọc bảng gốc bằng `LOCK TABLE ONLY public.customers` và `FROM ONLY public.customers`. PostgreSQL cho phép bảng con kế thừa có mã trùng với bảng cha. Các hàng này nằm ngoài phạm vi của `customers-v1`.
- **B → C.** Hỗ trợ kết hợp các phép so sánh nguyên bằng AND, nhóm bằng ngoặc và `SortKey IS NULL` hoặc `IS NOT NULL`. Điều kiện dùng cùng một binder theo thứ tự xuất hiện, kể cả với RPC gửi ngược thứ tự. OR, IS NULL trên trường khác và toán tử chưa duyệt trả 50001. [Mẫu và kết quả](g4/workload.md) chốt phạm vi. Phiên bản ánh xạ vẫn là `customers-v1`.
- **A ↔ C.** `Backend::new(config, ca_pem)` xây chính sách kết nối, `Session::connect(&backend)` mở phiên, `session.cancel().await` dùng cùng chính sách TLS và hostname. `Backend::probe()` kiểm tra đăng nhập, schema, quyền và SELECT 1 bằng kết nối riêng. Quyền được kiểm tra lại trước khi đọc bảng. Xem [cấu hình](g4/operations.md).
- **A → D.** `stream::run` trả `Read(n)`, `Cancelled`, `Close` hoặc lỗi I/O. Đường tiếp nhận tín hiệu vẫn được theo dõi khi thao tác ghi TLS bị chặn. Hủy giữa gói dẫn đến đóng phiên. Khi gửi được DONE_ATTN thì chỉ xác nhận đã nhận tín hiệu. D xác nhận dọn lệnh độc lập bằng PostgreSQL.
- **D → ứng dụng.** Hành vi TDS đã hỗ trợ ở G3 được giữ cho client tham chiếu. Kiểm tra framing, LOGIN7, schema và quyền chặt hơn. Khi nâng cấp, kiểm tra trước cấu hình driver, quyền PG và CA. Nếu phải quay lui, khôi phục cả image lẫn cấu hình cùng phiên bản. Không đưa cấu hình PG rõ của lab sang mạng thật.

### CHG-001 · Thứ tự phản hồi và dọn phiên sau khi cập nhật G4

1. A/D tạo `tokio::sync::mpsc::channel(8)`. C gọi `Session::execute(&mut self, &QueryPlan, Sender<Vec<Value>>)`. Trong cùng tác vụ, A/D theo dõi dữ liệu đến từ client, đọc kênh và chạy future của C. C chờ chỗ trống trước khi yêu cầu hàng tiếp theo từ `RowStream`.
2. Schema nằm trong plan. A dùng `ResponseWriter::start` trước hàng đầu tiên đã kiểm tra, hoặc sau `Ok(0)` cho tập rỗng. Gửi hàng đầu ngay. Các hàng còn lại ghép trong gói tối đa 4.096 byte. Giới hạn cộng dồn là 1.000 hàng và 1 MiB ước tính cho dữ liệu hàng. Bộ đệm của driver và hệ điều hành nằm ngoài con số đó.
3. Chỉ `Ok(n)` từ executor xác nhận đọc xong và commit thành công nếu có giao dịch. Kênh đóng riêng lẻ chưa đủ. A gửi hết hàng trong kênh, kiểm tra số hàng bằng n rồi mới kết thúc thành công. SQLBatch dùng DONE. RPC dùng DONEINPROC, RETURNSTATUS và DONEPROC.
4. Nếu C trả lỗi muộn, A gửi ERROR 50002 cùng DONE hoặc DONEPROC có cờ lỗi khi đường truyền còn đồng bộ rồi đóng. Không gửi lại bất kỳ hàng nào. Client phải bỏ toàn bộ kết quả dở dang.
5. ATTENTION hợp lệ là gói 0x06 rỗng. Khi đang xử lý, A/D dừng future đọc, dùng `Session::cancel()` của đúng kết nối với thời hạn gửi 1 giây và trả DONE_ATTN nếu còn ghi được. ACK và giá trị `pg_cancel_sent` không xác nhận riêng rằng PG đã hết truy vấn. D kiểm tra lại bằng `pg_stat_activity`. Đóng phiên sau hủy, mất kết nối hoặc lỗi 50002. Hủy tới sau DONE cũng được xác nhận rồi đóng phiên.
6. PostgreSQL giới hạn 5 giây mỗi statement. Vòng thực thi và truyền hàng gồm cả gói kết thúc có thời hạn chung 10 giây. Khi ghi bị chặn, ATTENTION hoặc ngắt kết nối có thể dừng vòng truyền ngay. Đọc phần còn lại của ATTENTION, gửi hủy PG và ghi ACK có giới hạn riêng 1 giây cho từng bước. Không nối ACK vào gói dở. Chưa hỗ trợ tái dùng phiên sau hủy.

## Mẫu xuyên suốt RPC-01

Client gửi `@minId int` với giá trị `0`. A giải mã lời gọi bằng tên hoặc mã thủ tục tương ứng. B nhận phần statement và bind riêng.

```sql
SELECT TOP (2) [Id], [Name]
FROM [dbo].[Customers]
WHERE [Id] > @minId
ORDER BY [Id] ASC;
```

C cung cấp catalog mẫu `customers-v1` với `Id → customer_id int4 NOT NULL`, `Name → customer_name varchar(50) NULL`, `SortKey → sort_key int4 NULL`. Kiểu logic của Name là `nvarchar(50)`. Kiểm tra giới hạn theo đơn vị mã UTF-16 của SQL Server, không chỉ theo số ký tự PG.

```json
{
  "mappingVersion": "customers-v1",
  "readsCustomers": true,
  "sql": "SELECT customer_id AS \"Id\", customer_name AS \"Name\" FROM ONLY public.customers WHERE customer_id > $1::integer ORDER BY customer_id ASC LIMIT 2",
  "binds": [{"position": 1, "from": "@minId", "pgType": "int4"}],
  "columns": [
    {"label": "Id", "logical": "int", "physical": "int4", "nullable": false},
    {"label": "Name", "logical": "nvarchar(50)", "physical": "varchar", "nullable": true}
  ]
}
```

C kiểm tra quyền, mappingVersion và schema trả về, sau đó đưa vào kênh các hàng `[1, null]`, `[2, "Huế"]`. A mã hóa NULL đúng kiểu và dữ liệu Unicode. D kiểm tra `GetName`, `GetFieldType`, `IsDBNull`, giá trị và kết thúc result set. Nếu đổi tham số thành NULL vẫn phải có schema dù không có hàng.

## Quy tắc xử lý lỗi

| Mã nội bộ | Hành vi quan sát được |
|---|---|
| LoginDenied | Không tạo phiên sử dụng được, không tiết lộ lý do chi tiết về tài khoản |
| UnsupportedFeature / InvalidParameter | Trả lỗi trước khi chạy statement, không thực thi nửa batch. Có thể tiếp tục nếu phiên còn đồng bộ |
| CatalogChanged / TypeMismatch | Không trả metadata sai. Hủy kết quả, vô hiệu snapshot và đóng phiên nếu cần kết nối lại |
| Cancelled / DeadlineExceeded | Dừng đọc, yêu cầu hủy PG, hoàn tất thủ tục ATTENTION nếu có, đóng phiên bị hủy |
| BackendUnavailable / StreamInterrupted | Trả lỗi nếu kênh còn hợp lệ, nếu không thì đóng. Không phát lại truy vấn đã gửi một phần |

PoC trả lỗi đăng nhập 18456 (state 1, class 14), từ chối truy vấn 50001 và lỗi backend hoặc schema 50002 (state 1, class 16). Lỗi 50001 cho phép thử lệnh tiếp theo. Lỗi 50002 làm đóng phiên. ATTENTION đã thử khi chờ khóa trong SES-01. Không chuyển tiếp thông báo nội bộ có tên máy, SQL thô, giá trị bind hay bí mật.

**Quyền thay đổi.** Bên tạo và các bên tiêu thụ cùng duyệt theo [quy trình tích hợp](coordination.md). Khi thay đổi ngữ nghĩa, phải tăng phiên bản, cập nhật ví dụ và chạy lại ca liên quan. Mã lỗi nội bộ không thay cho mã lỗi SQL Server trên đường truyền.
