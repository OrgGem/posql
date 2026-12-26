# G9.1 · Đọc một bảng PostgreSQL qua TDS

**Ngày 26-12-2026.** Ba nghiệp vụ đọc qua EF Core LINQ, Dapper và Tedious đã đạt **9/9 tổ hợp, 30/30 biến thể** trên hồ sơ `catalog-v1`. Nếu phát lại đúng bộ 5 câu LINQ của G9.0, kết quả tăng từ **0/5 lên 3/5**. Lọc theo tham số chuỗi và COUNT còn bị từ chối. Các số này chỉ mô tả hai bộ thử với dữ liệu tổng hợp.

[Kế hoạch trên GitHub](https://github.com/OrgGem/posql/tree/plan/g9) · [Chạy thử](runbook.md) · [Kiến trúc Rust](../architecture.md#g9--kiến-trúc-rust) · [Bàn giao A–D](../status.md#bàn-giao-g9)

## Bản kiểm thử

- Kế hoạch `plan/g9` tại `2898cf4`. Mã dịch vụ Rust tại `03c73f6`. Bản ghép `4271fb7804ac0e50d32ea26d9671b8bc7289c0a1` là đầu vào sạch của bộ ứng dụng và bộ hồi quy. Các thay đổi sau đó trên `g91/integration` bổ sung kiểm thử, tài liệu và bằng chứng. Mã Rust và các tệp Cargo giữ nguyên.
- Lab khởi tạo PostgreSQL 17.12 và schema trước khi chạy dịch vụ. Kết nối TDS và PG đều xác minh TLS. Dùng .NET SDK 10.0.405, Microsoft.Data.SqlClient 6.1.8, EF Core 10.0.6, Dapper 2.1.66, Node.js 24.22.3 và Tedious 18.6.1. EF và Dapper dùng chung SqlClient. Tedious kiểm đường TDS độc lập. Chỉ máy kiểm thử cần .NET, Node.js và Python.
- [Cấu hình](../../crates/posql-catalog/src/lab.toml) công bố Customers và Regions. [Bộ kiểm](../../tests/clients/orm/g91.py) tạo dữ liệu trước khi kết nối, không chạy migration qua gateway. Kiểm giá trị theo [bộ ca đã chốt](../../tests/clients/orm/cases.json), chưa dùng SQL Server làm đối chứng.

## Kết quả từng nghiệp vụ

| Nghiệp vụ | Biến thể trên mỗi client | EF Core LINQ | Dapper | Tedious |
|---|---|---:|---:|---:|
| R01 · Tra theo Id | 2 trả Huế, 1 trả tên NULL, 99 không có hàng | 3/3 | 3/3 | 3/3 |
| R02 · TOP có tham số | Lấy 0, 1 và 3 hàng theo khóa tăng dần | 3/3 | 3/3 | 3/3 |
| R03 · OFFSET và FETCH | Bỏ 0, 1, 2 và 3 hàng, lấy tối đa 2. Các trang trả 2, 2, 1 và 0 hàng | 4/4 | 4/4 | 4/4 |

[Báo cáo từng câu](../evidence/g9/4271fb7/catalog-v1.json) ghi tham số, số hàng, metadata và chuỗi lần dùng lại statement. Các client kiểm dữ liệu, thứ tự và metadata kể cả khi không có hàng. EF thực thi LINQ và dựng đối tượng. Mỗi đường dùng một kết nối. Ngoài bảng điểm, Tedious đọc `Regions` bằng SQLBatch với bí danh `AreaId`, mã vùng và cờ bit. Tổng cộng có 31 truy vấn thành công trước khi thử các trường hợp từ chối.

EF Core dùng chung một tham số cho `Skip(2).Take(2)` và hai tham số khi hai số khác nhau. Lúc đầu bộ thử đòi hai tham số ở cả hai trường hợp. Đã sửa kỳ vọng dựa trên SQL thực nhận và kiểm cả hai lần đổi dạng SQL. EF dùng lại statement 5 lần, Dapper 7 lần và Tedious 7 lần. Bản thân compiler vẫn giữ quy tắc tham số hóa và bộ nhớ đệm một câu trên mỗi phiên.

## So sánh trực tiếp với G9.0

Đã phát lại [bộ cũ](baseline.md) trên cùng binary. Kết quả chi tiết của [hai hồ sơ cũ](../evidence/g9/4271fb7/legacy.json) khớp [mốc ban đầu](../evidence/g9/44854f0/clients.json). Các lệnh và kiểu tham số .NET của [lượt catalog-v1](../evidence/g9/4271fb7/comparison.json) trùng với bộ cũ.

| Đường kiểm | customers-v1 | sales-v2 | catalog-v1 | Khác biệt trên catalog-v1 |
|---|---:|---:|---:|---|
| EF Core LINQ | 0/5 | 0/5 | 3/5 | Đạt `linq-id`, `linq-page`, `linq-offset`. `linq-string` và `linq-count` trả 50001 |
| EF Core SQL viết tay | 3/3 | 3/3 | 2/3 | `SELECT 1 AS [Value]` thiếu nguồn bảng nên trả 50001. Cần lưu ý nếu ứng dụng dùng câu này để thử kết nối |
| Dapper | 2/2 | 2/2 | 2/2 | Hai câu đọc Customers đạt |
| Tedious | 0/2 | 0/2 | 2/2 | Khởi tạo phiên và hai câu thử đạt |

Hồ sơ mặc định vẫn là `customers-v1`. Các cấu hình cũ tiếp tục dùng compiler riêng. Phải chọn `POSQL_SQL_PROFILE=catalog-v1` kèm `POSQL_CATALOG_FILE` để nhận đường đọc mới.

## Kiểm tra catalog và phiên

- Server từ chối khởi động nếu thiếu bảng, sai role hoặc TOML còn trỏ tới bảng đã chuyển đi. Sau khi đổi đích vật lý thành `"Lab.Office"."Service Areas"` và cột `"Area Code"` trong TOML, khởi động lại cùng binary và chạy đúng 11 lượt đọc Tedious.
- Mười câu ngoài phạm vi trả 50001, gồm truy cập cột ẩn trong SELECT, WHERE và ORDER BY, sai bí danh, tên vật lý, `*`, so sánh chuỗi, nhiều lệnh, UPDATE và FETCH 0. Câu hợp lệ tiếp theo trên cùng phiên vẫn đọc đúng.
- Sau khi đã đọc thành công, lần lượt cấp UPDATE trên cột ẩn, bỏ khóa chính, đổi kiểu cột hoặc thu hồi SELECT. Mỗi lần, `/ready` trả 503 và truy vấn trả 50002. Sau khi khôi phục, readiness trở lại 200. Thay bảng bằng bảng hợp lệ có OID mới thì phiên đang mở đọc đúng dữ liệu mới. Sau khi dọn không còn phiên PG của client.
- Role PG cần SELECT cấp bảng để lấy khóa. Người kết nối trực tiếp bằng role này có thể đọc cả cột chưa công bố. Cần bảo vệ thông tin đăng nhập PG và chỉ cấp cho gateway. Chính sách cột của TOML có hiệu lực trên đường qua PoSQL.

## Hồi quy và image

**53/53 bước đạt ngay lượt đầu** trên `4271fb7` từ 02:34 đến 03:02 UTC. [Danh mục và thời lượng](../evidence/g9/4271fb7/regression/functional/coverage.json) · [Tóm tắt từng lệnh](../evidence/g9/4271fb7/regression/checks.log) · [Manifest với 51 tệp bằng chứng](../evidence/g9/4271fb7/regression/manifest.json). Bản lưu có lệnh mẫu và mã băm log. Log gốc được giữ ngoài Git.

| Nhóm kiểm | Kết quả |
|---|---|
| Công cụ và đơn vị | fmt, Clippy với `-D warnings`, doctest, lint 5 workflow. 144 test Rust chạy mặc định và 70 test Python đạt. Tám test Rust đánh dấu `ignored` được chạy riêng qua bộ đo compiler, ba ca chờ khóa và bốn bộ PG có fixture |
| Tích hợp | PostgreSQL, SQL tham chiếu, smoke, G4 đến G7, hủy, ngắt kết nối, rollback và thu hồi tài nguyên. LOAD-01 đạt 9/9 lượt mặc định và 9/9 lượt CI |
| SQL cũ | [10 mẫu từ compiler](../evidence/g9/4271fb7/regression/plans/compiler-sql.json) và [5 câu đối chứng](../evidence/g9/4271fb7/regression/plans/direct-sql.json) khớp bản G8.1 |
| Lập kế hoạch PG | Tập một triệu Orders, bốn trang cùng dữ liệu. Số nút Sort từng trang từ [1, 1, 1, 1](../evidence/g9/4271fb7/regression/plans/million-before.json) xuống [0, 0, 0, 0](../evidence/g9/4271fb7/regression/plans/million-after.json) khi so sánh G7 `f31d5a7` với bản ghép `4271fb7`. Đây là phép kiểm giữ hành vi G8 trên đường Sales |
| Giới hạn PG | [Năm triệu Customers](../evidence/g9/4271fb7/regression/plans/limits.json), [22 giao dịch TLS](../evidence/g9/4271fb7/regression/plans/overflow.json), có cả kiểm tra rollback và dọn phiên |
| G8–G8.1 | [Tiếp nhận phiên và dọn sau lỗi](../evidence/g9/4271fb7/regression/functional/lab.json), [TLS](../evidence/g9/4271fb7/regression/functional/tls.json), [ghi log](../evidence/g9/4271fb7/regression/functional/log.json), [lỗi muộn tại client](../evidence/g9/4271fb7/regression/plans/overflow-client.json) trên cả hai cấu hình cũ |
| Kiểm nhanh và đóng gói | [32/32 đường không chấm điểm](../evidence/g9/4271fb7/regression/quick/result.json), không có vi phạm. Cả hai image qua kiểm cấu trúc và hai cấu hình cũ |

### Kiểm thêm catalog-v1 trên hai image

Đã chạy [bộ bổ sung](../../tests/clients/orm/images.py) ở `93a3adf` trên chính [image từ mã nguồn](../evidence/g9/4271fb7/image-source.json) và [image đóng gói từ binary cục bộ](../evidence/g9/4271fb7/image-offline.json) của lượt hồi quy. Mỗi image đọc TOML gắn chỉ đọc và chạy lại 10 câu LINQ, 10 câu Dapper và 11 câu Tedious. Cả hai cho cùng kết quả. Những lần chạy lại không cộng vào 9 tổ hợp hoặc 53 bước.

- Giá trị NULL qua RPC trả tập rỗng. Truy vấn theo hai khóa `-2147483648` và `2147483647` nhận đúng hàng. Gửi lại lệnh khởi tạo Tedious sau khi đọc trả 50001, câu hợp lệ kế tiếp thành công.
- Trên tập 1.001 hàng, TOP 1.000 trả đủ và đúng thứ tự. Đọc không đặt TOP nhận 1.000 hàng tạm, sau đó 50002 và kết nối đóng. Ứng dụng phải bỏ kết quả dở.
- Thay collation, cho phép NULL ngoài cấu hình hoặc cấp quyền ghi qua role kế thừa đều làm readiness trả 503 cho đến khi khôi phục. Trên kết nối đang mở, hai lần đọc rồi thay bảng cho chuỗi `select_hit = 0, 1, 0`. Sau khi OID đổi, gateway chuẩn bị lại statement và trả dữ liệu mới. Không còn phiên PG sau khi dọn.

### Xác minh từ bản sao cùng mã nguồn

Lệnh dưới đây kiểm bằng chứng hồi quy đã lưu, bản phát hành theo mã băm, ID hai image và tệp đầu vào chung của các lượt thử. Khóa `g8` trong manifest cũ chỉ binary ứng viên của lượt này.

```bash
PYTHONPATH=tests python3 - docs/evidence/g9/4271fb7 <<'PY'
from pathlib import Path
import sys
import g81_verify as v
base = Path(sys.argv[1])
root = base / "regression"
lock = v.read(root, "manifest.json")
assert lock["criteria"] == v.CRITERIA and lock["pg_digest"] == v.g7_pg.PG_DIGEST
assert lock["evidence"] == v.lab_files(root) and lock["tools"] == v.tool_hashes()
assert v.check_functional(root, lock) == lock["images"]
app = v.read(base, "catalog-v1.json")
assert app["revision"] == lock["revision"] and not app["dirty"] and app["passed"]
assert (app["combinations"], app["variants"]) == (9, 30)
assert app["sha256"]["gateway"] == lock["sha256"]["g8"]
for name in ("legacy", "comparison"):
    sample = v.read(base, name + ".json")
    assert sample["sha256"]["gateway"] == app["sha256"]["gateway"]
for kind in ("source", "offline"):
    image = v.read(base, "image-" + kind + ".json")
    assert image["passed"] and image["image"] == lock["images"][kind]
    for key, digest in app["sha256"].items():
        if key != "gateway":
            assert image["sha256"][key] == digest
print("PASS", lock["revision"], len(lock["evidence"]), "regression artifacts")
PY
```

## Phạm vi còn mở

G9.1 thực hiện một SELECT trên một bảng được khai báo, đầu ra int, bit và nvarchar(50), bind int. Chỉ chiếu chuỗi. Giá trị nhỏ nhất của int32 dùng bind. Literal `-2147483648` chưa được nhận. Đổi TOML cần khởi động lại. Chưa có nạp nóng hoặc kiểm lịch sử ID giữa các lần khởi động. Xem [hợp đồng hiện hành](runbook.md) và [ma trận đọc G9](coverage.md).

[G9.2](../g9.md) sẽ bổ sung tham số chuỗi và collation, COUNT, JOIN và đổi phiên bản khi có phiên cũ. Chưa có CRUD đầy đủ, migration, stored procedure tổng quát hoặc chứng nhận thay thế SQL Server. **PERF-08 tiếp tục hoãn**. Không chạy vòng sàng lọc G8.1 hoặc 207 đường. **Staging mở 0/11**. [Q-01, Q-03 và Q-04](../g4/inputs.md) vẫn cần dữ liệu và tiêu chí vận hành thực. Không đưa lưu lượng ứng dụng thật vào lab.
