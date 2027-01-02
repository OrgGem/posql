# Kiến trúc hệ thống và cấu trúc thư mục

## G9 · Kiến trúc Rust

**[G9.10 · Kiến trúc đã ghép](g9.10.md#kiến-trúc-và-thư-mục)**. Theo [ADR 0016](decisions/0016-g910.md), format 10 phân biệt danh sách tham số rời và một biến NVARCHAR chứa mảng int. Rust giữ riêng kiểu trên TDS, vai trò slot trong cây và kiểu int4[] khi bind PG. [Compiler](../crates/posql-compiler/src/catalog/resolve/) và [adapter](../crates/posql-postgres/src/catalog/read/collection.rs) cùng kiểm [miền int32 hoặc null](../crates/posql-core/src/). Adapter kiểm cây theo snapshot trước BEGIN và đối chiếu lại nguồn vật lý, FK và quyền dưới khóa. OPENJSON chỉ dùng trong bộ lọc đã duyệt. [Phạm vi từng luồng](status.md#bàn-giao-g910).

**[G9.9 · Kiến trúc đã ghép](g9.9.md#kiến-trúc-và-thư-mục)**. [ADR 0015](decisions/0015-g99.md) mở rộng cây biểu thức của Rust cho SELECT và WHERE, giữ slot và nguồn theo thứ tự cây T-SQL. PostgreSQL kiểm độc lập kiểu, nullable và nguồn kể cả khi không có hàng. Chỉ format 9 bật phép mới.

**[G9.8 · Khối SELECT trong Rust](g9.8.md#kiến-trúc-và-thư-mục)**. [Compiler](../crates/posql-compiler/src/catalog/resolve/blocks.rs) phân giải từng phạm vi tên và chỉ cấp slot một lần cho toàn câu. [BlockPlan](../crates/posql-core/src/blocks.rs) lưu liên kết, thứ tự, cận trang và nguồn từng cột. [Adapter PG](../crates/posql-postgres/src/catalog/blocks.rs) kiểm lại các quy tắc dưới khóa rồi stream một tập kết quả theo vị trí. Trang giới hạn ở khối cha. Trần 1.000 hàng và 1 MiB áp dụng sau JOIN. Client dựng quan hệ. [ADR 0014](decisions/0014-g98.md) · [v0.15](contracts.md#v015--chg-015) · [Các ca kiểm](g9.8/acceptance.md).

**[G9.7 · Kiến trúc Rust](g9.7.md#kiến-trúc-và-thư-mục)**. Với format 7, B phân giải biểu thức theo kiểu và vị trí trong truy vấn. [ReadProof](../crates/posql-core/src/read.rs) ghi các nút theo thứ tự phụ thuộc, nguồn cột, vai trò của tham số và giới hạn kết quả. C kiểm lại trên catalog đã khóa. A giữ metadata ổn định khi thay đổi giá trị bind. [ADR 0013](decisions/0013-g97.md) · [v0.14](contracts.md#v014--chg-014) · [Kết quả](g9.7/results.md).

**[G9.6 · Đã kiểm trong lab](g9.6.md#kiến-trúc-và-thư-mục)** thêm mô tả trang ở gốc kế hoạch. B phân giải khóa đến từng lần xuất hiện của bảng. C xác minh lại dựa trên PK/FK và quyền của snapshot hiện hành. PG cắt trang sau các phép toán. A gửi đúng schema dù trang rỗng. [ADR 0012](decisions/0012-g96.md) · [Hợp đồng Rust](contracts.md#v013--chg-013).

**[G9.5 · Đã kiểm trong lab](g9.5.md#kiến-trúc-và-thư-mục)** mở format 5. [ADR 0011](decisions/0011-g95.md) tách phạm vi tên, liên kết tương quan và bảng vật lý. Cùng một cây đã kiểm sinh một câu PostgreSQL có bind và một schema kết quả. CTE không có quyền riêng. C xác minh nguồn tới bảng cơ sở trước metadata. [Giao diện Rust](contracts.md#v012--chg-012).

**[G9.4](g9.4.md#kiến-trúc-và-thư-mục)** giữ sáu crate Rust của dịch vụ. Thêm [`posql-bench`](g9.4/performance.md#công-cụ-và-trách-nhiệm) vào workspace để điều phối lab từ S0. Công cụ chạy ngoài gateway và không đi vào image dịch vụ. [ADR 0010](decisions/0010-g94.md) phân biệt nguồn theo bí danh SQL với bảng vật lý duy nhất cần khóa. Hai nhánh tập hợp có phạm vi tên riêng, dùng chung các slot và một giao dịch chỉ đọc. [Hợp đồng v0.11](contracts.md#v011--chg-011) chỉ áp dụng khi chọn format 4.

**[G9.3](g9.3.md#kiến-trúc-và-ranh-giới-thư-mục)** giữ sáu crate và bổ sung thông tin kiểu, nguồn biểu thức và miền vật lý xuyên suốt từ TDS tới PostgreSQL. [ADR 0009](decisions/0009-g93.md) áp dụng trong [CHG-010](contracts.md#v010--chg-010). [Format 3](g9.3/runbook.md) giữ kiểu của tham số NULL, nguồn biểu thức và danh sách cột phụ thuộc, kiểm ràng buộc trên PG 17.12 trước khi trả metadata. [Bản ghép G9.2](g9.2/results.md) vẫn dùng hợp đồng v0.9.

**Dịch vụ tiếp tục là một binary Rust.** [Lộ trình](roadmap.md) phân biệt chức năng hiện có với thiết kế mới. G9.1 bổ sung crate thứ sáu [`posql-catalog`](../crates/posql-catalog/src/lib.rs) cho [catalog ánh xạ](decisions/0006-catalog.md). [Bước phân giải](decisions/0007-resolved-plan.md) và phát SQL nằm trong `posql-compiler`. Mọi luồng dùng cùng hợp đồng kiểu. PostgreSQL thực hiện tối ưu vật lý.

```text
Ứng dụng SQL Server → TDS qua TLS → phiên Rust với danh tính và bản catalog cố định
    │
    ├─ Khởi tạo đã hỗ trợ → cập nhật trạng thái phiên hoặc trả lỗi TDS
    └─ SQLBatch hoặc RPC → cú pháp T-SQL → phân giải tên, quyền, kiểu
        → ResolvedPlan → SQL PostgreSQL và bind có kiểu
        → khóa và kiểm chứng ánh xạ bằng role của phiên → thực thi, giới hạn kết quả
        → kiểm kiểu từng cột → metadata, hàng và trạng thái TDS → ứng dụng
```

Cây mã của [G9.1](g9/results.md) giữ đường biên dịch cũ trong `lib.rs` và `sales.rs`. Hồ sơ mới không thử lại bằng một hồ sơ cũ nếu gặp lỗi.

```text
crates/
  posql-core/src/        Kind, Column, QueryPlan, Source, bind và hạn mức dùng chung
  posql-catalog/src/     Cấu hình TOML, định danh, quyền, CatalogSnapshot
  posql-compiler/src/
    catalog/resolve.rs   Phạm vi tên, kiểu, vị trí bind và kiểm giới hạn
    catalog.rs           ResolvedPlan và phát SQL PG, không chuyển tiếp SQL thô
  posql-tds/src/         Gói TDS, TLS, RPC, metadata và mã hóa kết quả
  posql-postgres/src/    Kiểm catalog, khóa, giao dịch, bind, đọc hàng và hủy
  posql-server/src/      TCP, xác thực, vòng đời phiên, công bố phiên bản catalog
tests/clients/
  dotnet/                Client SqlClient hồi quy
  orm/                   Ứng dụng độc lập EF Core, Dapper và Tedious
docs/
  decisions/             ADR catalog và kế hoạch truy vấn có kiểu
  g9/                    Phạm vi, giao thức, số liệu đo đầu vào
  evidence/g9/           Báo cáo đã loại dữ liệu kết nối, theo SHA gateway
  streams/               Bàn giao A, B, C, D
```

`posql-core` không phụ thuộc parser, giao thức hay driver. `posql-catalog` phụ thuộc core. B và C cùng dùng catalog, không truy cập module nội bộ của nhau. Server ghép các thành phần và truyền snapshot đã duyệt. TDS không tự tra PG. Dữ liệu điều khiển luồng, mã lỗi và kết quả phải đi qua kiểu Rust đã định nghĩa. Giữ [.dockerignore](../.dockerignore) giới hạn đầu vào image. .NET, Node.js và Python chỉ dùng ở máy kiểm thử.

[So sánh trước thay đổi](g9/baseline.md) · [Các mốc G9.0–G9.8](g9.md) · [Bàn giao A–D](coordination.md#điều-phối-g9)

### G9.2 · Từ lệnh của ORM đến hàng TDS

[Hợp đồng v0.9](contracts.md#v09--chg-009) bổ sung ba dạng đọc và cơ chế nạp lại trong cùng sáu crate Rust. [Bộ thử bên ngoài](../tests/clients/orm) có nhiệm vụ sinh và xác nhận lệnh ứng dụng. Gateway không chạy EF, Dapper hoặc Node.

```text
SQLBatch / RPC → posql-tds → posql-server giữ một Generation cho phiên
                                   │
                  posql-catalog ◄──┼──► posql-compiler
                     snapshot      │     AST → phân giải → SQL + bind
                                   ▼
                        posql-core · QueryPlan
                                   │
                     posql-postgres · giao dịch chỉ đọc
                          khóa → kiểm hợp đồng → thực thi
                                   │
                           hàng + trạng thái cuối
                                   ▼
                     posql-tds · metadata → ROW → DONE hoặc lỗi
```

Ở [bộ phân giải](../crates/posql-compiler/src/catalog/resolve.rs), nguồn cột là vị trí bảng và ID cột. `COUNT(*)` có nguồn tính toán riêng. Khi JOIN, thứ tự khóa PG được sắp theo tên vật lý để nhất quán giữa xác minh và truy vấn. Nhãn, nullable và kiểm OID của kết quả vẫn theo nguồn logic. [Cache](../crates/posql-postgres/src/prepared.rs) thuộc phiên và phải phân biệt kiểu bind, độ dài, OID và epoch.

[Nạp lại](../crates/posql-server/src/reload.rs) dùng cấu hình ngoài TDS. Ứng viên được phân tích và [kiểm tương thích](../crates/posql-catalog/src/reload.rs) trước khi mở probe riêng. Đợi PG không giữ khóa công bố. Luồng tín hiệu ưu tiên dừng dịch vụ. Khi công bố, một lần đổi cặp snapshot và backend chấm dứt nhận lệnh mới trên phiên cũ. Lệnh đã nhận có hạn hoàn tất. Không chuyển cache hoặc phát lại lệnh qua phiên bản. [Quy trình khôi phục](g9.2/runbook.md) mô tả giới hạn theo tiến trình và việc kiểm lịch sử tên qua lần khởi động.

## G8.1 · Bản ghép sau review

[ADR 0005](decisions/0005-g8.1.md) giữ các ranh giới crate và hai hồ sơ G8. Trong [kế hoạch](g8.1.md), đường xử lý một lệnh và đường ghi sự kiện có vòng đời độc lập.

```text
Client SqlClient → P theo nguồn → TLS và LOGIN7 → kiểm lại nguồn → S → một phiên PG
                    │                                                │
                    └─ từ chối hoặc hết hạn → trả P                  ├─ compiler → QueryPlan
                                                                     └─ PG → kênh hàng → TDS
Server và PG → thử gửi sự kiện → hàng đợi hữu hạn → luồng ghi
                      └─ đầy hoặc đóng → tăng bộ đếm mất log
```

[Luồng A](g8.1/operations.md) quản lý chỗ cuối và trạng thái IP. D và A cung cấp cách chuyển sự kiện PG qua giao diện dùng chung, tránh để crate PG phụ thuộc server. [B](g8.1/limits.md) dùng trần hàng trong core khi sinh SQL. [C](g8.1/postgres.md) giữ kiểm tra riêng khi nhận hàng thứ 1.001, hủy giao dịch và báo lỗi muộn. [D](g8.1/acceptance.md) đối chiếu từng phần trên cùng ứng viên. Trạng thái bên dưới mô tả các bản đã có.

## G8 · Tách chỗ bắt tay và chỗ phiên

[ADR 0004](decisions/0004-g8.md) giữ năm crate và hai hồ sơ SQL của G7. Hai thay đổi nằm ở vòng đời kết nối và SQL gửi xuống PG. [Hợp đồng v0.7](contracts.md) áp dụng cho bản ghép G8. [G7 vẫn là mốc lab](g8/results.md).

```text
SqlClient → TCP → A giữ chỗ bắt tay P và hạn mức IP
                   ├─ PRELOGIN → TLS → LOGIN7 hợp lệ
                   │                     ↓
                   │                A lấy chỗ S, trả P và lượt IP
                   │                     ↓
                   │                C mở PG → A gửi LOGINACK
                   │                     ↓
                   │                B phân loại → A xử lý lệnh phiên
                   │                           ↘ B sinh SQL theo khóa đã ánh xạ
                   │                              C khóa bảng, kiểm PK và quyền
                   │                              C đọc PG → A gửi kết quả TDS
                   └─ Từ chối hoặc hết hạn → đóng và trả chỗ đang giữ

HTTP nội bộ → /ready kiểm P, S và trạng thái dừng → probe PG riêng
```

[A](g8/admission.md) giữ tối đa P + S tác vụ kết nối đang xử lý. Hạn PRELOGIN nằm trong hạn đăng nhập tổng. Giữ S cho đến hết vòng đời phiên. [B](g8/order-by.md) chỉ thay đổi cách ghi ORDER BY cho khóa chính đơn. [C](g8/plans.md) xác minh lại khóa chính khi đang giữ ACCESS SHARE ở từng trang. Khi ánh xạ sai, không thực thi SELECT dữ liệu. Tất cả giới hạn phản hồi, cách hủy và kênh hàng của G7 giữ nguyên.

**Vị trí triển khai.** A thêm `crates/posql-server/src/admission.rs`, cập nhật cấu hình, bắt tay, health và metrics. B sửa `crates/posql-compiler/src/{lib,sales}.rs`. C giữ kiểm tra ở `posql-postgres`, đồng bộ `examples/sales_load.rs`, mở rộng bộ thử PG. D thêm công cụ G8 dưới `tests/` và workflow thủ công trong `.github/workflows/`. [Thứ tự ghép](coordination.md) quy định người sửa tệp chung.

## G7 · Hai đường xử lý

[ADR 0003](decisions/0003-sales.md) giữ một tiến trình Rust, một kết nối PostgreSQL cho mỗi phiên đăng nhập và năm crate hiện có. Ứng viên `f31d5a7` triển khai [G7](g7.md) theo sơ đồ dưới đây.

```text
SqlClient 6.1.8 → A · TLS, LOGIN7, SQLBatch hoặc RPC
                         ↓
                 B · Phân loại toàn bộ yêu cầu
                         ├─ Ngoài phạm vi → 50001, không gửi tới PG
                         ├─ Lệnh S → A · Trạng thái phiên và token trả lời
                         └─ QueryPlan → C · Khóa, xác minh, chạy SELECT
                                                 ↓
                       A · Ghi TDS ← Kênh 8 hàng ← PostgreSQL
                              ↓
                       D · Client so dữ liệu, metadata và trạng thái phiên
```

Lệnh phiên và dữ liệu đều đi qua xác thực và giới hạn khung. D là luồng kiểm thử bên ngoài gateway. B sở hữu quy tắc phân loại. A sở hữu trạng thái từng phiên và gửi phản hồi. C kiểm tra từng bảng trước khi thực thi. [Hợp đồng v0.6](contracts.md) nêu cách xử lý OID, kiểu bit và lỗi. Readiness của tiến trình sales-v2 kiểm cả hai bảng, còn tiến trình mặc định không phụ thuộc Orders.

**Cấu hình khởi động.** `POSQL_SQL_PROFILE` chọn `customers-v1` khi thiếu biến. Giá trị `sales-v2` bật thêm S/J/K và bắt buộc hai bảng khi kiểm tra readiness. Giá trị rỗng hoặc không nhận diện chặn khởi động. Biến này độc lập với `POSQL_MODE` điều khiển TLS và `POSQL_PROFILE` bật đo thời gian. Không có lệnh TDS đổi hồ sơ.

**Trạng thái.** A giữ NOCOUNT trong vòng lặp của kết nối đã xác thực. B trả `Command::Session` hoặc `Command::Query`. C chỉ nhận nhánh thứ hai. Với `Source::CustomersOrders`, C khóa Customers rồi Orders, kiểm lại quyền và định danh của cả hai. Mỗi trang là một giao dịch đọc riêng. Client giữ OrderId cuối sau khi đóng reader thành công. Mẫu đếm K và các trang J có thể thấy các lần commit khác nhau. Xem [mẫu và giới hạn](g7/workload.md) và [quy tắc giữ tệp](coordination.md).

### Đường đọc nhiều hàng

1. [Compiler](../crates/posql-compiler/src/lib.rs) thu thập tối đa 32 tham số theo thứ tự dùng. Biểu thức đã kiểm tra được ghi vào bộ đệm SQL đích. Mỗi yêu cầu có bảng vị trí riêng.
2. [PostgreSQL](../crates/posql-postgres/src/lib.rs) gửi BEGIN READ ONLY và LOCK trong một batch hằng rồi gửi kiểm tra catalog trên cùng kết nối. PostgreSQL thực thi theo thứ tự gửi. Chỉ khi cả hai phản hồi thành công mới chuẩn bị hoặc dùng lại SELECT. Khóa được giữ qua lần đọc. [Bộ quản lý giao dịch](../crates/posql-postgres/src/transaction.rs) chờ COMMIT khi đã đọc xong, hoặc đợi ROLLBACK trước lần thực thi kế tiếp nếu bị hủy.
3. [Tác vụ phiên](../crates/posql-server/src/stream.rs) lấy ngay từ một tới tám hàng đang có trong kênh. C giữ trước các chỗ trống trong kênh. Khi đầy, C chỉ chờ một chỗ. Trong khi gửi nhóm này, cùng tác vụ không đọc thêm từ PG. [Bộ ghi TDS](../crates/posql-tds/src/response.rs) mượn schema của QueryPlan, gửi ngay hàng đầu, kiểm schema theo nhóm, kiểm từng giá trị và tiếp tục đóng gói 4.096 byte. Chỉ gửi DONE thành công sau khi khớp số hàng và nhận kết quả hoàn tất từ PG.
4. [Chẩn đoán](../tests/g7_diagnose.py) chạy tách khỏi [lịch đo](g7/benchmark.md). Biến `POSQL_PROFILE=1` chỉ dùng trong phép đo từng công đoạn. Dùng [kết quả chính thức](g7/results.md) để đánh giá tốc độ và mức tài nguyên.

## G6 · Phân trang do client điều khiển

Theo [hợp đồng v0.5](contracts.md), mỗi trang đi qua cùng đường xử lý SELECT như G5. Điểm thay đổi trong gateway là compiler. `Binder::top` kiểm tra giá trị RPC trong 0–1.000 rồi giữ vị trí trước các cột và điều kiện WHERE. Với [trang tiếp theo](g6/workload.md), client có thể gửi mốc trước cỡ trang nhưng SQL PG luôn dùng `LIMIT $1::integer` và so Id với `$2::integer`. Dùng ORDER BY Id duy nhất khi TOP là tham số.

Client chọn cỡ dương và chỉ giữ Id cuối khi đã đọc trọn trang. Sau lỗi, bỏ kết quả dở. Sau trang rỗng, dừng. Có thể đổi kết nối giữa hai trang đã nhận đầy đủ. Mỗi trang kiểm tra lại quyền và schema trong giao dịch riêng. Do đó, nếu có thay đổi đã commit giữa hai lần đọc, dãy kết quả có thể khác dữ liệu tại thời điểm bắt đầu. Xem [quyết định và giới hạn](decisions/0002-pagination.md).

## Ứng viên G5 trong lab

Giữ luồng dữ liệu G4. A mã hóa Name một lần theo UTF-16, điền lại độ dài, bỏ cả hàng tạm nếu vượt giới hạn. B vẫn biên dịch và gắn tham số cho từng yêu cầu. C chuẩn bị câu kiểm tra catalog và giữ tối đa một câu SELECT bảng trên mỗi kết nối. D kiểm tra bằng cả PostgreSQL trực tiếp lẫn hai binary phục vụ cùng một client.

1. Với mỗi truy vấn bảng, C mở giao dịch chỉ đọc. Gửi khóa bảng rồi gửi truy vấn catalog trên cùng kết nối trước khi đợi phản hồi. PostgreSQL thực hiện theo thứ tự.
2. Chỉ gửi câu đọc dữ liệu khi khóa thành công, quyền và schema đều hợp lệ. So OID hiện tại, phiên bản mapping, SQL và kiểu bind trước khi dùng lại câu SELECT. Nạp giá trị mới, kiểm tra metadata kể cả khi không có hàng.
3. Khi lỗi hay hủy, bỏ các câu đã chuẩn bị. Không lưu hàng, kết quả kiểm tra quyền hay giá trị tham số. Các giới hạn kênh, gói, hàng và phiên giữ nguyên. Xem [CHG-003](contracts.md) và [số đo riêng của C](streams/c-postgres.md).

## G4 trong lab

Gateway chạy bằng binary Rust hoặc image Linux không đặc quyền. Kết nối thực được kiểm tra qua `Microsoft.Data.SqlClient → posql-server → posql-tds / posql-compiler → posql-postgres → PostgreSQL 17`. Rust tự xử lý giao thức phía server. Không có SQL Server hay mock trả sẵn dữ liệu trong luồng chạy.

Mỗi truy vấn bảng kiểm tra kiểu, nullability và khóa chính của mapping cố định trong một giao dịch chỉ đọc với khóa ACCESS SHARE. Tối đa 16 phiên TDS hoạt động, mỗi phiên giữ một kết nối PostgreSQL. Kết quả đi từ `RowStream` qua kênh 8 hàng sang `ResponseWriter`. Chặng SqlClient dùng TLS 1.2. Chặng PostgreSQL dùng loopback với `NoTls` khi chọn `lab`. Chế độ `staging` bắt buộc CA và xác minh danh tính trên cả truy vấn, probe và hủy lệnh. G4 chưa có catalog động, truy vấn hệ thống, pooling hay điều khiển transaction từ client.

Hai sơ đồ mô tả cấu hình G4 dùng TLS hai chặng trên hạ tầng tạm. Dùng [hợp đồng hiện hành](contracts.md) để tra kiểu dữ liệu và tín hiệu kết thúc.

## Cấu trúc triển khai

Một container PoSQL, một tiến trình Rust dùng Tokio, nhiều phiên TCP độc lập. Bên ngoài là driver Microsoft.Data.SqlClient và PostgreSQL 17 hiện có. Ứng dụng chỉ cần kết nối tới TDS nếu đáp ứng được [cấu hình thí điểm](contracts.md). PostgreSQL vẫn là nơi duy nhất giữ dữ liệu nghiệp vụ.

```mermaid
flowchart TB
  Client["Ứng dụng .NET · SqlClient"]
  subgraph Gateway["PoSQL · một tiến trình"]
    Wire["A · TDS 7.4, TLS, xác thực"]
    Session["A · Phiên và điều phối"]
    Health["D · HTTP loopback và số liệu"]
    Compile["B · sqlparser và quy tắc T-SQL"]
    Exec["C · tokio-postgres và kiểm tra kiểu"]
    Map["B/C · Ánh xạ customers-v1"]
    Encode["A · Mã hóa kết quả và lỗi"]
    Wire --> Session
    Health -->|Kiểm tra sẵn sàng| Exec
    Session -->|Số liệu| Health
    Session -->|QueryRequest| Compile
    Map --> Compile
    Map --> Exec
    Compile -->|QueryPlan| Exec
    Exec -->|Kênh 8 hàng| Encode
    Compile -->|Từ chối| Encode
  end
  Client -->|TCP 1433| Wire
  Encode -->|Cùng kết nối TDS| Client
  Exec <-->|TLS · 5432| PG[("PostgreSQL · quyền đọc")]
  Session -->|ATTENTION| Exec
```

**Luồng D** vận hành bộ kiểm thử từ bên ngoài bằng driver thật, kiểm tra log đã lọc và so sánh với fixture. D không phải một service nằm giữa client và database.

## Đường đi của một truy vấn có tham số

```mermaid
sequenceDiagram
    participant U as SqlClient
    participant W as A · TDS và phiên
    participant B as B · Compiler
    participant C as C · Executor
    participant P as PostgreSQL
    U->>W: PRELOGIN, TLS, LOGIN7
    W->>C: Lấy kết nối theo quyền và database
    C->>P: TLS và phiên đọc, timeout 5 giây
    P-->>C: Sẵn sàng
    C-->>W: Phiên PostgreSQL
    W-->>U: Phản hồi đăng nhập hợp lệ
    U->>W: RPC sp_executesql với tham số int
    W->>B: SQL và tham số, mapping tĩnh
    alt Truy vấn nằm trong phạm vi
        B-->>W: QueryPlan có kiểu và vị trí bind
        W->>C: Thực thi plan trong phiên hiện tại
        C->>P: ACCESS SHARE và kiểm tra catalog
        alt Hủy khi chờ khóa
            U->>W: ATTENTION
            W->>P: Yêu cầu hủy qua TLS riêng
            W-->>U: DONE_ATTN nếu còn đồng bộ, đóng phiên
        else Đọc kết quả
            C->>P: SQL và giá trị tách riêng
            P-->>C: Kiểu vật lý và dữ liệu
            C-->>W: Hàng đầu đã kiểm tra hoặc tập rỗng
            W-->>U: COLMETADATA
            loop Các hàng theo thứ tự
                C-->>W: Kênh tối đa 8 hàng
                W-->>U: ROW trong gói tối đa 4096 byte
            end
            alt Thành công sau commit
                C-->>W: Ok với số hàng
                W-->>U: Kết thúc RPC thành công
            else Lỗi muộn
                C-->>W: Lỗi
                W-->>U: ERROR và DONEPROC lỗi, đóng phiên
            end
        end
    else Cú pháp hoặc kiểu chưa hỗ trợ
        B-->>W: Từ chối trước khi truy vấn PG
        W-->>U: ERROR và trạng thái kết thúc lỗi
    end
```

### TDS và phiên

- G4 dùng TDS 7.4 với `tokio-native-tls` và danh tính máy chủ PKCS#12 do CA thử nghiệm ký. Không đưa khóa riêng vào Git. Đóng gói TLS handshake theo PRELOGIN của TDS 7.x, sau đó bảo vệ lưu lượng đăng nhập và dữ liệu. Kiểm tra chứng chỉ, giới hạn thời gian bắt tay và kích thước gói. Không tự hạ cấp mã hóa.
- SQL Authentication tại gateway dùng danh tính thử nghiệm riêng. Cấu hình ánh xạ danh tính sang một database và vai trò PostgreSQL tối thiểu. Lấy bí mật từ kho bí mật khi chạy. Không dùng mật khẩu client làm chuỗi kết nối PG.
- Gắn một kết nối PostgreSQL cho mỗi phiên TDS đã đăng nhập. Một lệnh hoạt động mỗi phiên. Luồng A sở hữu vòng đời phiên, luồng C sở hữu kết nối vật lý. Tắt MARS và pooling phía client. Chưa thêm pool cho `tokio-postgres` trong mốc đầu.
- G4 từ chối lệnh SET và truy vấn hệ thống. Mỗi lệnh mới cần được đặc tả trước khi hỗ trợ. Ví dụ, `SET NOCOUNT` tác động đến cờ đếm hàng của phản hồi. Mọi thay đổi trạng thái phải có kiểm thử. Không giả thành công với `SET` lạ hoặc công bố phiên bản SQL Server mà ứng dụng hiểu là hỗ trợ đầy đủ.

### Biên dịch và kiểm soát truy cập

1. Giải mã SQLBatch hoặc RPC. Kiểm tra toàn bộ batch trước khi làm bất kỳ việc gì có tác dụng phụ. Dừng khi có nhiều statement trong cấu hình ban đầu.
2. `sqlparser` 0.64 với `MsSqlDialect` tạo cây cú pháp. Compiler chuyển phần hợp lệ sang biểu diễn trung gian có kiểu của PoSQL. Chỉ chấp nhận các nút, bảng, cột, hàm, toán tử và kiểu đã duyệt. `SELECT INTO`, hàm chưa biết và hint chưa hỗ trợ đều bị từ chối.
3. Phân giải `dbo.Customers.Name` sang `public.customers.customer_name` qua catalog gắn với quyền và phiên bản mapping. Tên không phân giải duy nhất phải báo lỗi. Bảo toàn nhãn cột mà ứng dụng đọc.
4. Suy luận kiểu T-SQL, thứ tự NULL, giới hạn TOP và thứ tự tham số. Sinh SQL với tên đối tượng đã kiểm tra, quote đúng, schema đầy đủ và giá trị bind riêng. Truy vấn phải khớp [hợp đồng](contracts.md).
5. Dùng quyền PG chỉ đọc, search path cố định, giới hạn thời gian và danh sách hàm được phép. Với môi trường thật, xác minh cả TLS đến PG. Cấu hình mapping mới phải được kiểm tra rồi phát hành nguyên khối. Nếu catalog không còn khớp, dừng truy vấn và yêu cầu kết nối lại.

### Trả kết quả và lỗi

C so sánh `mapping_version`, số cột, kiểu và độ dài của cột với plan. C chỉ yêu cầu hàng kế tiếp khi đã giữ được chỗ trống trong kênh. A ghép các hàng vào gói TDS 4.096 byte và gửi ngay hàng đầu tiên. Hàng thứ 1.001 hoặc hàng khiến tổng dữ liệu vượt 1 MiB sẽ gây lỗi. Giới hạn này không bao gồm bộ nhớ của TLS, driver và hệ điều hành.

`posql-server/src/stream.rs` theo dõi client và future thực thi trong cùng tác vụ. Khi client hủy, ngắt kết nối hoặc hết hạn truyền, gateway dừng đọc và dùng token hủy của đúng phiên PG. Một phiên đã hủy sẽ đóng, kể cả khi đã gửi DONE_ATTN. Kênh điều khiển vẫn nhận ATTENTION khi ghi TLS bị chặn. Nếu đã bắt đầu ghi dở một gói, gateway đóng kết nối sau bước hủy và không nối thêm ACK. SES-01 kiểm chứng hủy khi chờ khóa. [CAN-04](g4/results.md) kết hợp thao tác ghi TLS bị chặn với đọc PG đang chờ khóa. ERR-02 kiểm chứng client đọc chậm và lỗi muộn trong lúc truyền dữ liệu.

Chỉ báo thành công khi C đã hoàn tất, A đã gửi hết hàng và số hàng trùng khớp. Nếu bộ đọc gặp lỗi trong khi truyền, trả ERROR và trạng thái kết thúc lỗi nếu đường truyền còn dùng được. Đóng phiên, không phát lại truy vấn. Ứng dụng phải bỏ toàn bộ kết quả dở dang.

### Đường ghi dự kiến sau MVP

Tách sang mốc riêng sau G4. Xác định quyền ghi, kiểu trả về, hành vi `OUTPUT` và cách tác động của trigger. Xử lý transaction manager request, transaction descriptor, commit, rollback, lỗi giữa giao dịch và mất kết nối khi chưa biết kết quả commit. Chưa có bằng chứng thì từ chối ghi, không retry tự động.

## Cây thư mục hiện tại

Dùng một Cargo workspace để xây và kiểm thử từng crate độc lập. Cây dưới đây mô tả ranh giới trách nhiệm. Xem [vận hành G4](g4/operations.md) để tra cấu hình, số liệu và cách dừng dịch vụ.

```text
posql/
├── Cargo.toml                          D · manifest chung
├── rust-toolchain.toml                 D · Rust 1.95.0
├── Cargo.lock                          D · khóa phiên bản phụ thuộc
├── Dockerfile                          D · image không đặc quyền
├── .github/workflows/gateway.yml        D · kiểm tra CI và job tải
├── .github/workflows/g5.yml             D · tải ba đường, chỉ chạy thủ công
├── .github/workflows/g6.yml             D · đối chứng G5 và phân trang
├── .github/workflows/g7.yml             D · 93 đường đo thủ công
├── .github/workflows/g8.yml             D · 207 đường đo thủ công, hai job nối tiếp
├── deploy/                             D · cấu hình, kiểm tra image và build cục bộ
├── crates/
│   ├── posql-core/                     D · hợp đồng do A/B/C cùng duyệt
│   ├── posql-server/                   D · ghép module, cấu hình, vòng lặp Tokio
│   │   ├── src/main.rs                 A · xác thực và vòng đời phiên
│   │   ├── src/admission.rs            A · hạn mức trước và sau xác thực, nguồn IP
│   │   ├── src/login.rs                A · thời hạn và chuyển chỗ P sang S
│   │   ├── src/config.rs               D · cấu hình và bí mật lúc chạy
│   │   ├── src/health.rs               D · kiểm tra trạng thái trên loopback
│   │   ├── src/metrics.rs              D · Prometheus
│   │   └── src/stream.rs               A/D · hàng, hủy và kết thúc truy vấn
│   ├── posql-tds/                      A · codec, TLS, LOGIN7 và token
│   │   └── examples/response_bench.rs  A · đo bộ ghi với bộ nhớ và TLS
│   ├── posql-compiler/                 B · phân tích cú pháp, kiểu, bind, sinh SQL
│   │   └── src/sales.rs               B · lệnh phiên, JOIN và COUNT
│   └── posql-postgres/                 C · thực thi, kiểm tra schema, đổi kiểu
│       ├── src/backend.rs              C · chính sách kết nối và TLS
│       ├── src/prepared.rs             C · câu lệnh được giữ theo phiên
│       ├── src/pagination.rs           C · thử riêng trên PostgreSQL tạm
│       ├── src/profile.rs              C · đồng hồ PostgreSQL
│       ├── src/sales.rs                C · kiểm thử hai bảng và quyền
│       ├── src/sales/plans.rs          C · kế hoạch trên một triệu đơn
│       ├── examples/sales_load.rs      C · đọc trực tiếp qua TLS
│       └── examples/pg_load.rs         C/D · đối chứng trực tiếp
├── tests/
│   ├── smoke.py                        D · điều phối lab và PostgreSQL tạm
│   ├── g4.py                           D · TLS, hủy, sức chứa và dừng
│   ├── g4_image.py                     D · SqlClient qua image và PG có TLS
│   ├── load.py                         D · đo và đối chiếu hai đường truy cập
│   ├── g5_lab.py                       D · chẩn đoán, TLS và BACK-05
│   ├── g5_load.py                      D · đo ba đường, tiến độ và đánh giá
│   ├── test_g5.py                      D · kiểm tra bộ đo và ngưỡng
│   ├── g6_lab.py                       D · phân trang, TLS và BACK-06
│   ├── g6_pg.py                        C · truy vấn đã chuẩn bị, EXPLAIN và quyền
│   ├── g6_load.py                      D · bộ đo REG-06 và LOAD-06
│   ├── test_g6.py                      D · kiểm tra kết quả và trường hợp biên
│   ├── g7_pg.py                        C · dữ liệu F/L, quyền, OID và EXPLAIN
│   ├── g7_stall.py                     A/C · đồng bộ hủy khi ghi dở
│   ├── g7_lab.py                       D · ngữ nghĩa, TLS và quay lui G6
│   ├── g7_load.py                      D · đo cùng RPC và LOAD-07
│   ├── test_g7.py                      D · kiểm thử bộ chấm điểm
│   ├── g8_lab.py                       D · ADM, PEER, LIFE, dữ liệu và quay lui G7
│   ├── g8_load.py                      D · 114 đường so G7/G8
│   ├── g8_verify.py                    D · đối chiếu đủ 207 đường
│   ├── test_g8.py                      B/D · lịch và bộ chấm
│   ├── test_g8_pg.py                   C · kiểm cây thực thi
│   └── clients/dotnet/                 D · kiểm thử với Microsoft.Data.SqlClient
└── docs/
    ├── status.md                       Mốc tích hợp và rủi ro liên luồng
    ├── architecture.md                 Cấu trúc và vòng đời
    ├── plan.md                         Lịch G0–G3 và điều kiện nghiệm thu
    ├── g4.md                           Kế hoạch G4 của bốn luồng
    ├── contracts.md                    Ngữ nghĩa tại ranh giới module
    ├── acceptance.md                   Mã ca, kỳ vọng, bằng chứng
    ├── coordination.md                 Cách cập nhật và bàn giao
    ├── streams/                        Một tệp công việc mỗi luồng
    ├── evidence/                       Bằng chứng từng mốc theo revision
    ├── g4/                             Đầu vào, ca nghiệm thu và kết quả G4
    ├── g5.md                           Kế hoạch G5 của bốn luồng
    ├── g5/                             Phép đo, nghiệm thu và kết quả G5
    ├── g6.md                           Kế hoạch G6 của bốn luồng
    ├── g6/                             Mẫu phân trang, phép đo, nghiệm thu và kết quả
    ├── g7.md                           Lịch ghép và phạm vi G7
    ├── g7/                             Mẫu, tiêu chí, phép đo và kết quả G7
    ├── g8.md                           Kế hoạch G8 và thứ tự ghép
    ├── g8/                             SQL, tiếp nhận, PG, tiêu chí, kết quả và phạm vi
    ├── decisions/                      Lý do quyết định và hệ quả
    └── examples/                       Dữ liệu mẫu chạy độc lập
```

**Quy tắc phụ thuộc.** `posql-server` ghép các module. `posql-core` sở hữu kiểu dữ liệu dùng chung, độc lập với token trên đường truyền, AST của parser và kiểu dữ liệu riêng của driver. `posql-tds`, `posql-compiler` và `posql-postgres` trao đổi qua các kiểu đó. C# chỉ dùng cho ứng dụng kiểm thử, gateway chạy bằng Rust. Trong test tích hợp của C, `posql-compiler` là dev-dependency để thực thi trực tiếp SQL do B sinh.

**Phạm vi PoC.** Dùng PostgreSQL tạm, cô lập và tài khoản đọc. TLS trên chặng TDS và TLS trên chặng PostgreSQL là hai quyết định riêng. Trước khi mở mạng ra ngoài môi trường thử nghiệm, kiểm chứng TLS phía PostgreSQL, giới hạn tải, hủy và khả năng truyền kết quả lớn theo [ma trận G4](g4/acceptance.md).

## Năng lực vận hành cần đo

- Dùng [công thức Q-04](g4/inputs.md) cho số phiên của mỗi replica. Ví dụ PG cho phép 120 kết nối, dành 20 cho vận hành, 40 cho hệ khác và 8 cho probe cùng đường hủy. Khi chạy đồng thời hai replica, ngân sách PG còn 26 phiên mỗi bản. Cấu hình gateway G4 giới hạn tối đa 16 phiên mỗi bản. Tính cả replica mới khi cập nhật và dùng số liệu thực trước khi cấp tải.
- Lưu thời gian parse, chờ kết nối, tới hàng đầu tiên, tổng thời gian, số hàng, số byte, số lần từ chối và hủy. Dùng mã request trong log, tránh nhãn metrics theo từng session. Không ghi SQL thô, LOGIN7 hay giá trị tham số.
- Khi tăng tải, đo riêng chi phí compiler, băng thông và số phiên PG. Chỉ cache plan sau khi đo. Khóa cache phải phân biệt quyền, database, phiên bản mapping, tùy chọn phiên và kiểu tham số. Không cache kết quả trong MVP.
- Khi triển khai nhiều replica, cân bằng tải TCP theo kết nối. Khi thay phiên bản, ngừng nhận kết nối mới rồi chờ phiên cũ kết thúc có thời hạn. Phiên đang chạy không tự di chuyển qua replica khác. Chưa có cơ sở cam kết SLA.
