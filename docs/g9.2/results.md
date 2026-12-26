# G9.2 · Kết quả đọc qua TDS trong lab

**Bản ghép Rust `addb279` đạt 18/18 tổ hợp và 84/84 biến thể.** Trên cùng năm lệnh LINQ của G9.0, format 2 trả đúng 5/5. Format 1 giữ 3/5 và mỗi hồ sơ tĩnh giữ 0/5. Đây là tập đọc đã công bố trên schema PostgreSQL có sẵn. Chưa đo tỷ lệ thay thế SQL Server cho ứng dụng thật.

[Hợp đồng v0.9](../contracts.md#v09--chg-009) · [Tái hiện](runbook.md) · [Điều kiện đã chốt](acceptance.md) · [Bàn giao bốn luồng](../status.md#bàn-giao-g92) · [Manifest](../evidence/g9/addb279/g9.2/manifest.json)

## Từ mốc G9.1 đến bản ghép

Cả bốn nhánh triển khai dùng kế hoạch `6c91e36` và kiểu dùng chung `4997017`. Gateway vẫn gồm sáu crate Rust. A `7e3a882`, B `aaaf091`, C `2e535fb`, D `24797d1`. Ứng viên `addb279c92a8ea52bfcce207aa32f29f0d520230` được kiểm từ checkout sạch. [Quan sát bổ sung](../../tests/clients/orm/overlap92.py) chạy riêng từ checkout sạch `ef311aa` với cùng binary `dedbb8cded69…`. Commit này chỉ thêm hai tệp kiểm thử, không đổi gateway hoặc runner đã chấm.

| Nghiệp vụ | Biến thể mỗi client | EF Core LINQ | Dapper | Tedious |
|---|---:|---:|---:|---:|
| R01 · Tra Id có tham số | 3 | 3/3 | 3/3 | 3/3 |
| R02 · Sắp xếp và Take | 3 | 3/3 | 3/3 | 3/3 |
| R03 · Skip và Take | 4 | 4/4 | 4/4 | 4/4 |
| R04 · So tên Unicode và NULL | 10 | 10/10 | 10/10 | 10/10 |
| R05 · COUNT toàn bảng hoặc theo vùng | 4 | 4/4 | 4/4 | 4/4 |
| R06 · INNER và LEFT JOIN theo FK | 4 | 4/4 | 4/4 | 4/4 |
| **Tổng** | **28** | **28/28** | **28/28** | **28/28** |

- [Ca chuẩn](cases.json) và [ca cũ](../../tests/clients/orm/cases.json) tách ba khách hàng dùng cho phân trang khỏi chín khách hàng dùng cho ba nghiệp vụ sau. Có hai vùng. Lab chạy PG 17.12, hai đường driver là Microsoft.Data.SqlClient 6.1.8 và Tedious 18.6.1. EF Core SQL Server 10.0.6 sinh SQL từ LINQ. Dapper 2.1.66 dùng chung SqlClient.
- [Ma trận](../evidence/g9/addb279/g9.2/matrix.json) lưu lệnh LINQ do interceptor bắt lúc chạy, kiểu tham số, số hàng và kết quả kiểm metadata. Dapper đọc DTO và kiểm tập kế tiếp. Tedious kiểm cả loại token kết thúc và row count. EF và Dapper đọc schema trước hàng đầu, kể cả khi không có hàng. Tại R03.03, EF dùng lại `@p` cho cả hai giá trị 2.
- [Bảng từng ca](../evidence/g9/addb279/g9.2/cases.json) tổng hợp các kiểm tra đã qua của client. Epoch 1 theo cấu hình khởi động tắt reload. Số phiên sau dọn đo ở cuối mỗi nhóm client. Không suy diễn là có trace riêng cho từng lệnh. [Bộ đối chứng](../evidence/g9/addb279/g9.2/baseline91.json) giữ cả 54 lần từ chối 50001 ở G9.1.
- [Phát lại lệnh cũ](../evidence/g9/addb279/g9.2/comparison.json) giữ nguyên năm lệnh và kiểu bind trên bộ riêng mười hàng. `linq-string` trả đúng tập rỗng, `linq-count` trả 10. R04 có ca khớp dương. Dapper và Tedious đạt 2/2 mỗi client. EF raw đạt 2/3 vì `SELECT 1 AS [Value]` không có bảng vẫn bị chặn. [Format 1](../evidence/g9/addb279/g9.2/format1.json) và [hai hồ sơ tĩnh](../evidence/g9/addb279/g9.2/legacy.json) trùng kết quả đã lưu từ G9.1 và G9.0.

## Phát hiện khi ghép và xử lý review

**Lỗi R06.01 ở SqlClient.** Ban đầu Tedious đọc đủ kết quả INNER JOIN nhưng EF và Dapper báo lỗi kết nối khi đọc đến cuối. Cột `Active` bắt buộc được phát dưới dạng BITN. [Luồng A](../../crates/posql-tds/src/response.rs) đã chuyển sang BIT `0x32` với một byte giá trị, giữ BITN cho cột nullable. Bộ kiểm ghi nhận khác biệt wire cả với Regions trong format 1. Không đổi tên cột hay giá trị để làm các client khớp nhau.

**Phạm vi WHERE của JOIN.** Luồng B đã chặn so sánh chỉ giữa hai tham số hoặc hằng. Mỗi phép so sánh trên JOIN phải dùng cột int bên trái. Ca một bảng giữ quy tắc riêng.

[Review kế hoạch](../status.md#đồng-bộ-review-g92) có ba lưu ý. Quy tắc `eq_cs_as_space` cần bật rõ ràng cho từng cột. Phân biệt hoa thường, dấu và dạng Unicode, chỉ bỏ U+0020 ở cuối hai vế khi so bằng. Ứng dụng dùng collation không phân biệt hoa thường có thể nhận tập hàng khác. RELOAD-92 được kiểm riêng. Lỗi tràn COUNT vẫn báo 50002 trong lab, cần đối chứng số lỗi ở G10 và G15.

## Mười nhóm ngoài ma trận

| Nhóm | Quan sát và căn cứ |
|---|---|
| RPC-92 | [Giải mã](../../crates/posql-tds/src/rpc.rs) và [đường yêu cầu](../../crates/posql-server/src/typed_rpc.rs) kiểm tham số kiểu rõ, NULL, biên UTF-16, khung và dữ liệu lỗi. Hai driver có cách truyền đối số điều khiển khác nhau. Các tham số dữ liệu của bộ ứng dụng đều có tên |
| TEXT-92 | [Tedious](../../tests/clients/orm/tedious/g92.mjs) kiểm sáu trường hợp chuỗi bổ sung, bind int lẫn NVARCHAR, 12 lệnh bị chặn và đọc lại trên cùng phiên. Không tính thêm vào 84 ca |
| COUNT-92 | [Rust và PG thật](../evidence/g9/addb279/g9.2/guards.json) đếm 0, 1 và 1.001. Ép int ngoài miền trên PG trả SQLSTATE 22003. [Lỗi đi qua TDS](../../crates/posql-server/src/stream/count_overflow.rs) dùng backend mô phỏng, kiểm không có hàng, 50002, DONE hoặc DONEPROC thất bại và đóng phiên. Không tạo hơn hai tỷ hàng |
| JOIN-92 | [Compiler](../../crates/posql-compiler/src/catalog/tests.rs) kiểm tên mơ hồ, bí danh, khóa, điều kiện và nguồn thứ ba. R06 kiểm cả tập rỗng, false khác NULL và thứ tự chiếu |
| PG-92 | [Executor](../../crates/posql-postgres/src/catalog_lab.rs) đảo thứ tự khóa vật lý, thay hai OID và kiểm chín tình huống sai rồi khôi phục. [Qua TDS](../evidence/g9/addb279/g9.2/reload.json) xác nhận sáu tình huống mất FK, FK chưa validate, thu hồi SELECT hai phía, thay collation và cấp quyền ghi gián tiếp. Các lần này có /live 200, /ready 503, lỗi 50002, không phát hàng. /ready trở lại 200 sau phục hồi |
| CACHE-92 | [PG qua TLS](../evidence/g9/addb279/g9.2/guards.json) kiểm INT4 và TEXT, cỡ 50 và 4.000, epoch 1 và 2, nguồn và OID. Kiểm cả dữ liệu và việc dùng lại statement |
| RELOAD-92 | [Tín hiệu](../evidence/g9/addb279/g9.2/reload.json) và [đọc đang chạy](../evidence/g9/addb279/g9.2/overlap.json) kiểm không đổi, từ chối, thêm và đổi tên. Chi tiết bên dưới |
| CANCEL-92 | ATTENTION và ngắt khi chờ khóa, sau một hàng lúc SIGHUP hoặc SIGTERM, giới hạn 1.000 và lỗi muộn 1.001. Phiên PG về 0. Hết hạn giữa gói được kiểm bằng bài Rust có điểm đồng bộ |
| BACK-92 | G9.1 `4271fb7` đã từ chối tệp mới, khởi động lại bằng format 1 trên schema tương thích, /ready 200, 9/9 tổ hợp và 30/30 ca cũ. [G9.1 chạy trên bản mới](../evidence/g9/addb279/g9.2/catalog-v1.json) kiểm riêng |
| LAB-92 | Xem phần hồi quy, image và xác minh bên dưới |

## Nạp lại khi phiên còn hoạt động

1. Khi tắt reload, SIGHUP không đổi catalog. Khi bật, tệp trùng hoặc đổi thứ tự thuộc tính giữ epoch và phiên. Chín ca sai hoặc timeout bị từ chối. Probe dùng chung hạn mức với readiness. Nếu PG vẫn đang chờ khóa khi tiến trình dừng, PG có thể đợi tới `statement_timeout` 5 giây trước khi nhận thấy kết nối đã đóng. Bộ kiểm giữ khóa đến khi PG tự dọn, có biên quan sát 7 giây.
2. [Bộ kiểm đồng thời](../evidence/g9/addb279/g9.2/overlap.json) tạm dừng dòng byte TLS từ PG sau 65.536 byte, không giải mã. Khi thêm cột ở epoch 2 và đổi tên ở epoch 3, phiên cũ vẫn giữ giao dịch và khóa sau công bố. Phiên nhàn rỗi đóng. Phiên tạm dừng sau TLS, trước LOGIN7, tiếp tục bằng bản mới. Mỗi lần đọc đủ 1.000 hàng cũ và 1.000 hàng mới đúng metadata. Tedious ghi nhận DONE thành công và callback xong trước `ESOCKET` khi phiên cũ bị rút. Ứng dụng cần mở kết nối mới.
3. Cùng cột PG có thật, tên đã rút bị từ chối còn tên mới được nhận. Đã đối chiếu hai TOML trong Git từ `03c73f6` tới `4997017`, không có tên hoặc ID bị tái cấp. Lịch sử qua lần khởi động lại cần được kiểm ngoài tiến trình.
4. Với từng tổ hợp SIGHUP hoặc SIGTERM và ATTENTION hoặc ngắt kết nối, client đã đọc một hàng, không có DONE thành công, thấy `ECONNRESET` hoặc `ECLOSE`. Gateway ghi đã gửi hủy PG, số phiên PG sau dọn bằng 0. Không cam kết driver luôn nhận ACK khi kết nối đang đóng. Khâu mở PG, LOGINACK dở và hết hạn lúc ghi một phần gói được kiểm có kiểm soát trong Rust.

## Hồi quy và image

Bộ [53 bước](../evidence/g9/addb279/regression/functional/coverage.json) đạt 53/53 và `seal` xác nhận [51 tệp](../evidence/g9/addb279/regression/manifest.json) trên `addb279`. Đã kiểm fmt, Clippy `-D warnings`, 170 test Rust mặc định và 70 test Python. Tám test Rust được bỏ qua ở lần chạy mặc định đều có bước riêng trong lịch hồi quy. Test PG mới bật riêng qua feature `catalog-lab`.

- Lượt `smoke` đầu không lập được container vì Docker gặp cổng loopback 32836 đang bận. Đã dọn đúng container chưa chạy và dùng `--resume` trên cùng SHA. [Lịch sử](../evidence/g9/addb279/regression/checks.log) giữ cả hai lượt. Các bước còn lại qua lần đầu.
- Kiểm cũ gồm bốn trang không có Sort trên một triệu đơn và 22 giao dịch TLS với năm triệu khách. Bộ nhanh 32/32 không chấm điểm. Đợt này không chạy `screen` hoặc 207 đường.
- Source `5fdeca3f34df…` và offline `e0b5dbcf2bc8…` trùng ID ghi ở manifest. Khi kiểm ứng dụng trên image nguồn, lần đầu đọc xong nhưng dừng vì runner gọi `get_health` thừa đối số. Không tính lượt đó. D sửa đúng một dòng trong `g92.py` tại `35758ae`. Bản ghép runner `89870a5` dùng lại hai image, không build lại. So với `addb279`, chỉ hai tệp quan sát và thay đổi trên trong thư mục thử ORM khác nhau.
- [Hai image](../evidence/g9/addb279/g9.2/images.json) đều đạt 84/84 biến thể format 2, cùng 12 lệnh bị từ chối và các ca bind bổ sung. Format 1 trên mỗi image đạt 30/30 ca cũ, kiểm bổ sung Regions, giới hạn, thay đổi quyền và OID. Các lượt trên image không tăng mẫu số. Cả hai dùng cấu hình gắn chỉ đọc.
- [Chạy lại trên host](../evidence/g9/addb279/g9.2/observer-recheck.json) bằng runner sửa lỗi cho kết quả trùng ma trận, đối chứng và reload sau khi loại đúng hai trường thay đổi là SHA runner và mã băm `g92.py`. Bộ xác minh so cả hai bản. Lượt quan sát TLS dùng lại gói Node cài cục bộ có cùng lockfile vì cache npm ngoại tuyến thiếu một gói.

## Xác minh lại

Từ checkout chứa tài liệu và bằng chứng, chạy lệnh sau. Chương trình đọc tệp, kiểm mã băm, kết quả theo từng ca, hai mốc đối chứng, hồi quy và hai image. Không cần dịch vụ đang chạy.

```bash
PYTHONDONTWRITEBYTECODE=1 python3 docs/g9.2/verify.py
```

PERF-08 và 207 đường tiếp tục hoãn. Staging mở 0/11. Chế độ TLS của lab dùng loopback và các container tạm. Chưa thử SQL Server thật, dữ liệu ứng dụng, ghi, migration hoặc thủ tục. G9.3 còn phần kiểu dữ liệu, biểu thức và quy tắc ép kiểu.
