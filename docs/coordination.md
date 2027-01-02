# Phối hợp giữa các luồng phát triển

## Điều phối G9

**Từ G9.2**, đọc [AGENTS.md](../AGENTS.md) và [quy trình nhánh](branch-review.md). Kế hoạch và code có nhánh review riêng theo cùng quy tắc `review/<nhánh nguồn>`. Chỉ hệ thống tự động của chủ dự án được ghi vào `review/**`. Agent đọc báo cáo và sửa trên nhánh nguồn. D duy trì [sổ nhánh G9.10](status.md#đồng-bộ-review-g910) và [kết quả đồng bộ G9.9](status.md#đồng-bộ-review-g99). A/B/C/D đồng bộ khi nhận việc, mỗi 15 phút trong phiên hoạt động, trước và sau push, trước ghép và bàn giao. Khi có thay đổi ở kế hoạch hoặc nhánh phụ thuộc, chuyển cho các luồng bị ảnh hưởng kèm SHA mới và quyết định xử lý. Không tự thay SHA nền của công việc đang chạy.

[Hướng sản phẩm](roadmap.md) · [Lịch theo chức năng](g9.md) · [Bằng chứng ban đầu](g9/baseline.md) · [Cấu trúc Rust](architecture.md#g9--kiến-trúc-rust)

Đầu ra của mỗi lượt ghép là một luồng nghiệp vụ chạy từ client qua TDS đến PostgreSQL và quay lại. Giữ lịch 207 đường G8.1 ở trạng thái hoãn. D duy trì bảng trạng thái theo từng tổ hợp nghiệp vụ và driver. Mọi ca chưa chạy vẫn thuộc mẫu số đã khóa. Staging mở 0/11.

| Mốc | Ai giao gì | Ai xác nhận |
|---|---|---|
| G9.0 | D giao câu lệnh tổng hợp, phiên bản driver, dữ liệu kỳ vọng, trạng thái khởi tạo và lỗi. A lập danh sách token và lệnh SET | B/C xác định ranh giới giữa từ chối ở RPC, compiler, kiểm quyền, PG và giải mã |
| G9.1 | B giao snapshot khởi động, kiểu Rust và kế hoạch đọc. C xác nhận ánh xạ và quyền. A kiểm khởi tạo Tedious và metadata | D kiểm R01–R03 trên ba client, thêm bảng khác và ca từ chối. Không thay LINQ bằng SQL tay |
| G9.2 | A/B/C giao bind chuỗi, JOIN, COUNT, đổi catalog còn phiên cũ | D kiểm R01–R06, thay schema, thu hồi quyền và hoàn tác cấu hình |
| [G9.3](g9.3.md) | D khóa kiểu và dữ liệu, A/B/C giao từng họ kiểu, cây biểu thức và chứng minh miền vật lý | D kiểm R01–R14, điều kiện dừng theo S0–S6 và đường lui về format 2 |
| [G9.4](g9.4.md) | D phát hành core, A kiểm TDS, B phân giải và C xác minh toàn bộ nguồn dưới khóa | D đối chiếu 324 ca, kiểm riêng giới hạn, hai image và quay lui G9.3. Bàn giao [BENCH-94](g9.4/performance.md) riêng từ S0 |
| [G9.5](g9.5.md) | A/B/C kiểm phạm vi tên, slot, kiểu, quyền và vòng đời truy vấn lồng. D giao kiểu chung và đối chứng | D kiểm 420 ca, 16 lần CTE, thêm bảng không đổi binary, quay lui và [BENCH-95](g9.5/performance.md) |
| [G9.6](g9.6.md) | A kiểm RPC, B chứng minh thứ tự, C kiểm khóa và nguồn, D giữ kiểu dùng chung và ứng dụng | 516 ca, 16 CTE, 93 trang duyệt thêm, quay lui và [BENCH-96](g9.6/performance.md) |
| [G9.7](g9.7.md) | D giao core và mẫu ứng dụng. A kiểm wire, B phân giải các biểu thức có kiểu, C kiểm nguồn và khóa | D xác nhận 660 lượt đọc + 16 CTE, 12 quy trình, thử mapping khác và quay lui |
| [G9.8](g9.8.md) | D chốt core và đáp án, A kiểm vị trí, B phân giải khối, C xác minh nguồn và khóa | D kiểm riêng 756 lần đọc, 16 CTE, 18 quy trình, T98, quyền và rollback |
| [G9.9 · tích hợp](g9.9.md) | D giao core và đối chứng, A kiểm TDS, B hạ biểu thức có kiểu, C kiểm lại kiểu và khóa | D kiểm 876 lượt, 16 CTE, 24 quy trình, 24 lượt T99 và các việc sau review G9.8 |
| [G9.10 · bản ghép Rust](g9.10.md) | D chốt kiểu và mẫu, A kiểm dây, B phân giải danh sách, C kiểm nguồn và mảng PG | D xác nhận 972 lượt, 30 quy trình, 20 lượt T910. [REG-910](g9.10/results.md#hồi-quy) còn mở BACK-05 và LOAD-01 CI |

Trong [bảng chung](status.md), lưu mã ca, SHA, phiên bản ứng dụng, mã băm catalog, chủ trì, trạng thái và điều kiện gỡ chặn. Mỗi luồng cập nhật tài liệu của mình khi hợp đồng thay đổi. D quản lý bằng chứng dưới `docs/evidence/g9/<sha>/`. Nếu đổi ngữ nghĩa, cập nhật ADR, hợp đồng kiểu và mẫu đối chiếu trước khi ghép. Không ghi SQL thực chưa ẩn dữ liệu, mật khẩu, chuỗi kết nối hoặc giá trị bind của ứng dụng.

### CHG-017

**G9.10 · Đã ghép tại `fa4b6f2`** · [v0.17](contracts.md#v017--chg-017) · [ADR 0016](decisions/0016-g910.md) · [S0–S6](g9.10.md#thứ-tự-ghép) · [Sổ nhánh](status.md#đồng-bộ-review-g910).

- D giao commit core trước và manifest của [lệnh, đáp án và nền v9](g9.10/acceptance.md). A ghi kiểu trên dây. B giao snapshot 10, cây đã phân giải, vị trí bind và nguồn. C đối chiếu bằng kiểu PG, quyền và kết quả độc lập. Nếu đổi ngữ nghĩa hoặc giới hạn, cập nhật ADR, fixture và test âm cùng lúc.
- Mỗi lần ghép, ghi SHA đầu nhánh, SHA phụ thuộc, ID nào đã qua hoặc trượt, lớp từ chối, kết quả kiểm lại và việc tiếp theo vào tài liệu luồng. D chốt ứng viên, cập nhật status và lưu bằng chứng theo SHA. Không đánh dấu đạt chỉ từ tổng số lượt.
- Theo dõi [quick và LOAD-01](g9.10/regression.md) tách khỏi APP-910. Không thay lịch gốc hoặc dữ liệu đã công bố. Hoãn 207 đường. Staging mở 0/11.

### CHG-016

**G9.9 · Đã ghép trên `4d7da84`** · [v0.16](contracts.md#v016--chg-016) · [ADR 0015](decisions/0015-g99.md) · [S0–S6](g9.9.md#thứ-tự-ghép-và-điều-kiện-chuyển-bước) · [Sổ nhánh và phụ thuộc](status.md#đồng-bộ-review-g99).

- D chốt kiểu và dữ liệu trước. A và C có thể kiểm độc lập với gói TDS mẫu và SQL PG đối chứng trong khi B phân giải biểu thức. B báo riêng các thay đổi dispatcher và format cho A/C. A nhận B trước khi xác nhận scalar trên dây.
- Khi giao, ghi SHA nền, SHA sở hữu, SHA phụ thuộc, thay đổi hợp đồng, mã ca, lệnh chạy, số đạt/tổng, phần chưa chạy và người nhận trong `docs/streams/` của luồng. Thay đổi ngữ nghĩa phải có ca cũ, ca mới, ca từ chối và ý kiến B/C về kiểu. D ghép từng bước vào `g99/integration` rồi chạy lại.
- D giữ riêng chứng cứ đo v8, S0–S5, S6 và bộ chẩn đoán LOAD-01. [Điểm còn lại sau review](g9.9.md#việc-còn-lại-sau-review-g98) có người phụ trách và điều kiện đóng riêng. Hoãn PERF-08 và 207 đường. Staging mở 0/11.

### CHG-015

**G9.8 · Tích hợp trên `71f3c4b`** · [v0.15](contracts.md#v015--chg-015) · [ADR 0014](decisions/0014-g98.md) · [Thứ tự ghép](g9.8.md#thứ-tự-ghép-và-điều-kiện-chuyển-bước) · [Bàn giao](status.md#bàn-giao-g98).

1. S0 D phát hành commit core chung, gồm cập nhật cơ học các constructor và match xuyên crate, mặc định chặn đường mới. B giao catalog và ID nguồn. A chạy fixture wire, C thử chứng cứ sai độc lập. A/B/C xác nhận giao diện trước khi mở v8. Không sửa đồng thời tệp chung.
2. S1–S4 B giao từng nhóm cùng dữ liệu nguồn, slot, cột và lỗi. C đối chiếu dưới khóa với PG. A giao quan sát trước compiler và sau khi stream. D so lệnh, hàng và đối tượng trên một commit ghép cho từng bước. Không ghép nhánh báo cáo.
3. S5–S6 D kiểm đủ quy trình, lịch sử lỗi, hai image và rollback. Mỗi luồng ghi mã việc, ca, SHA nguồn và phụ thuộc, digest, format, lệnh, kết quả mong đợi và thực tế, tầng sai đầu tiên, bằng chứng và người nhận tiếp. Cập nhật tại [sổ chung](status.md#đồng-bộ-review-g98) khi có thay đổi thực chất.
4. Nếu đổi quy tắc khóa, tên, kiểu hoặc giới hạn, dừng phần phụ thuộc, cập nhật hợp đồng, ADR và ca đối chứng trước khi tiếp tục. Không sửa đáp án để khớp đầu ra. Hoãn PERF-08 và 207 đường, staging mở 0/11.

### CHG-014

D giao `ReadProof` tại `b66ad4a`. Sau rà soát, B tách `Literal` khỏi `Slot` ở `ffeaa4d`, C kiểm hai vai trò ở `58e49ca`. Khi ghép riêng phải lấy cả hai commit. A dùng SQL thử đã ghim của D tại `d82cc2a`. D kiểm lại trên một checkout sạch. [Bảng giao nhận](status.md#bàn-giao-g97).

**[G9.7 · Ghép trên `226528c`](g9.7/results.md)** · [v0.14](contracts.md#v014--chg-014) · [ADR 0013](decisions/0013-g97.md) · [Sổ nhánh](status.md#đồng-bộ-review-g97).

1. Trước S0, D đối chiếu review kế hoạch và G9.6, ghi SHA đã chốt rồi phát hành commit core dùng chung với constructor mặc định. A/B/C nhận cùng commit. Mỗi thay đổi sau đó cần ghi rõ nhánh, SHA trước và sau, trường hoặc bất biến thay đổi, người nhận và ca buộc chạy lại.
2. S0–S2, A giao mẫu wire theo ID cho B, B giao từng dạng plan và phản ví dụ cho C. C cung cấp kết quả so quyền, vai trò slot và kiểu cho D. D lưu mốc ứng dụng từng client, kể cả trường hợp chưa thực thi được.
3. S3–S4, B/C phải cùng chứng minh khóa và số hàng. A/D kiểm vật thể ORM thực nhận. Nếu bất đồng, lưu ID đầu tiên, đầu vào tổng hợp, trạng thái từng lớp và SHA. Không sửa fixture để khớp với một cách triển khai.
4. S5–S6, D kiểm liên kết giữa các request, hồi quy và đường lui. Từng luồng ghi rõ ca đạt, sai, bị chặn hoặc chưa chạy vào bàn giao. D giữ hồ sơ [nghiệm thu](g9.7/acceptance.md) trên bản ghép. Không gộp điểm đo hiệu năng vào tiến độ chức năng.

### CHG-013

**[G9.6 · Đã kiểm chức năng trong lab](g9.6/results.md)** · [v0.13](contracts.md#v013--chg-013) · [ADR 0012](decisions/0012-g96.md) · [Sổ nhánh](status.md#đồng-bộ-review-g96).

1. D ghi SHA kế hoạch sau khi đọc review, chốt [fixture](g9.6/fixture.md), phát hành một commit giao diện build được gồm kiểu core và khởi tạo `None` trên đường cũ. B phát hành commit format 6 chưa mở cú pháp mới. A và C nhận đúng hai phụ thuộc này trước khi mở đường typed. Ghi SHA gốc, SHA nhận thực tế nếu cherry-pick, lệnh kiểm và kết quả.
2. Mỗi bước S0–S6 dùng sổ bàn giao ghi mã việc, nhánh, SHA, đầu vào, thay đổi giao diện, bằng chứng, vướng mắc, chủ sở hữu và điều kiện qua bước. A giao token, B giao SQL PG và thứ tự slot, C giao OID và cache hit, D ghép theo mã ca. Không lưu SQL ngoài fixture tổng hợp.
3. Khi đổi kiểu hoặc ngữ nghĩa, sửa ADR và ví dụ trước, thêm ca thất bại, chỉ ghép sau khi các bên nhận đã kiểm lại. Giữ trạng thái hiệu năng tách khỏi chức năng. Kiểm nhánh review khi bắt đầu, mỗi 15 phút làm việc, hai phía của push, trước ghép và bàn giao. Không ghi lên nhánh review.

### CHG-012

**[G9.5 · Đã ghép và kiểm trong lab](g9.5/results.md)** · [v0.12](contracts.md#v012--chg-012) · [ADR 0011](decisions/0011-g95.md) · [Sổ bàn giao](status.md#bàn-giao-g95). D khóa SHA kế hoạch và giao commit core build được, A/B/C ghi commit phụ thuộc vào sổ trước khi nhận. Không tự ghép cả nhánh khác để lấy một kiểu dùng chung. Khi cần thay giao diện, D cập nhật ví dụ, ca từ chối và trạng thái các nhánh bị ảnh hưởng.

Mỗi bước S0–S6 có một dòng tổng hợp và một bản ghi cho từng lỗi. Ghi `bước / mã việc và ca / chủ trì / SHA nguồn, phụ thuộc và bản ghép / client / digest và epoch / kiểu, slot, phạm vi, nguồn / kỳ vọng / quan sát tại tầng đầu tiên sai / lệnh lab / bằng chứng / quyết định / người nhận`. Với phép đo ghi thêm profile, mã mốc, hash A/B, nhóm, số mẫu và kết luận. Không lưu bind thực của ứng dụng.

- A và B xác nhận lệnh nhận trên dây trước khi D kết luận lỗi parser. B và C xác nhận schema kể cả khi rỗng trước khi A chốt token. C và A xác nhận rút phiên trước khi D chuyển binary.
- D kiểm đủ 12 cặp [nguồn và review](branch-review.md#kiểm-tra-từ-github) khi nhận việc, mỗi 15 phút, trước và sau push, trước ghép và bàn giao. Đổi hành vi, SHA hoặc dữ liệu thì đánh dấu lại các ca cần chạy. Review thiếu vẫn là đang chờ.

### CHG-011

**G9.4 · Đã ghép bốn luồng tại [`4183949`](g9.4/results.md)** · [v0.11](contracts.md#v011--chg-011) · [ADR 0010](decisions/0010-g94.md) · [Bảng chung](status.md#bàn-giao-g94). D kiểm đủ sáu cặp G9.4 và mọi báo cáo G9.3 thay đổi. Gốc chung `d29c78c`. Bản S0 `cd253ed` kiểm 180 ca cũ trên format 4. B sở hữu catalog, SQL và metadata logic. C duyệt miền vật lý. A duyệt mã hóa và vòng đời. D sở hữu core, dữ liệu, lockfile và quyết định ghép theo [S0–S6](g9.4.md#trình-tự-ghép).

Mỗi lần bàn giao ghi `mã việc / mã ca / SHA nguồn và phụ thuộc / format và digest / input, slot, cột trả về / kỳ vọng và quan sát / lệnh tái hiện / bằng chứng / người nhận / bước kế`. Nếu có lỗi, ghi tầng đầu tiên phát hiện và điều kiện kiểm lại. Dừng phần phụ thuộc khi đổi kiểu, giới hạn hoặc hợp đồng. Cập nhật ADR và ca kiểm trước khi ghép. Không sửa nhánh review hoặc tự push khi phát hiện báo cáo mới.

**Bàn giao BENCH-94 từ S0.** D giữ [lịch đo](g9.4/bench.toml), mốc của từng format và mã lượt. A giao thời điểm bắt đầu, ghi hàng và hoàn tất. B giao định danh ca, chữ ký tham số và các bước compiler. C giao SQL chuẩn, kết quả PG, cache, khóa và dọn phiên. D ghi `mốc / ca / client / format / SHA A và B / profile / dữ liệu / phiên / mẫu / kết luận / chủ trì` vào báo cáo riêng. Cập nhật sổ chung khi cảnh báo tái hiện, đổi mốc hoặc lịch trượt. Chốt diễn giải trước khi so lại.

### CHG-010

**G9.3 · Đã ghép bốn luồng** · [v0.10](contracts.md#v010--chg-010) · [ADR 0009](decisions/0009-g93.md) · [Thứ tự ghép](g9.3.md#trình-tự-ghép) · [Bàn giao](status.md#bàn-giao-g93). Thay đổi ảnh hưởng sáu crate Rust. Nền `ef93624`, giao diện `2d7ba6d`, bản ghép `b439cd3`. [Hồ sơ](g9.3/results.md) và [cách kiểm](g9.3/runbook.md) nối sang các SHA bàn giao.

- D sở hữu kiểu logic, giá trị có thể NULL, xuất xứ biểu thức, workspace và lockfile. A xác nhận khả năng biểu diễn cả hai chiều của kiểu TDS. B xác nhận luật phân giải, suy kiểu, ngữ nghĩa NULL và SQL đích. C xác nhận OID, typmod, ràng buộc và chi phí mỗi hàng. Cần cả bốn xác nhận trước khi bật một phép mới.
- Khi bàn giao ghi mã việc, mã ca, SHA nguồn và phụ thuộc, phiên bản và digest catalog, kiểu vào, kiểu ra, lệnh tái hiện, kết quả mong đợi và quan sát, bằng chứng và chủ trì bước kế. Nếu lỗi, nêu tầng phát hiện đầu tiên. Duy trì dữ liệu tổng hợp, không ghi thông tin đăng nhập hoặc truy vấn thật.
- D chặn ghép khi thay đổi hành vi format cũ, thiếu metadata lúc rỗng, mất chính xác hoặc thiếu bằng chứng kiểm miền. Khi cần thay đổi quy tắc, sửa ADR, bộ ca và hợp đồng trước, ghi các ca phải chạy lại. Không tự thay mẫu số khi một driver từ chối. Quay về binary và cấu hình G9.2 nếu không đạt [BACK-93](g9.3/acceptance.md#các-nhóm-bắt-buộc-ngoài-180-ca).

### CHG-009

**G9.2 · [Hợp đồng v0.9](contracts.md#v09--chg-009) · [ADR 0008](decisions/0008-g92.md) · [Bàn giao](status.md#bàn-giao-g92).** Cả bốn luồng dùng kế hoạch `6c91e36` và giao diện `4997017`. Bản ghép `addb279` dùng TOML format 2. D quản lý core, tích hợp, kiểm ứng dụng và [hồ sơ lab](g9.2/results.md). A quản lý server và TDS, B giữ compiler và catalog, C giữ PG. Tệp format 1 vẫn kiểm riêng với R01–R03. Đối chiếu lịch sử cấu hình, gồm các tên đã bỏ, trước khi khởi động tiến trình mới.

Mỗi luồng cập nhật [bảng chung](status.md#bàn-giao-g92) ngay khi đổi giao diện, gặp lỗi chặn hoặc giao bản mới. Bản ghi tối thiểu gồm mã việc và ca, chủ trì, SHA nền và phần việc, phiên bản TOML, lệnh tái hiện, kỳ vọng và kết quả, đường dẫn bằng chứng, nơi nhận và điều kiện gỡ chặn. D xác nhận ở từng mốc sau khi nhận kết quả độc lập từ luồng phụ thuộc. Nếu khác hợp đồng, dừng ghép phần liên quan, sửa ADR và khóa lại ca trước khi tiếp tục.

### CHG-008

**26-12-2026 · [Hợp đồng G9.1](contracts.md#v08--chg-008) · [Bàn giao](status.md#bàn-giao-g9).** Kích hoạt `catalog-v1` bằng hai biến môi trường, chỉ công bố sau khi PG xác minh thành công. Chốt 9 tổ hợp và 30 biến thể từ [cases.json](../tests/clients/orm/cases.json). Giữ nguyên mốc quay lui G7. [Hồ sơ G9.1](g9/results.md) tách ứng dụng, kiểm quyền, hồi quy, image và tình trạng staging. Khi đổi kiểu, quyền, giới hạn hoặc cách khởi tạo, thêm ca mới và công bố thay đổi hợp đồng.

## Điều phối G8.1

**25-12-2026 · [Lịch chung](g8.1.md) · [Tiến độ](status.md#bàn-giao-g81) · [Điều kiện đạt](g8.1/acceptance.md).** Đã đẩy [kế hoạch `d601ffd30f1efee84bd48c2fef3efdb4b839f529`](https://github.com/OrgGem/posql/tree/plan/g8.1) trên nền `eaa4db2`. Bốn nhánh triển khai gồm `g81/a-tds`, `g81/b-compiler`, `g81/c-postgres` và `g81/d-integration`. Mỗi phần có commit, chủ trì và bản ghi kiểm riêng trước khi ghép, kể cả khi cùng một người giữ nhiều vai trò. Giữ nguyên nhánh review G8 để đối chiếu.

| Đầu mối | Tệp được sửa khi triển khai | Hợp đồng bàn giao |
|---|---|---|
| [A](streams/a-tds.md#bàn-giao-g81) | `posql-server`, `posql-tds`, test tại crate | Ngày 2 giao C/D kiểu sự kiện, bộ đếm và điểm kết thúc ghi. Ngày 5 giao trạng thái P/S, IP và TLS. Ngày 10 giao kiểm chứng thực tế trên bản ghép |
| [B](streams/b-compiler.md#bàn-giao-g81) | `posql-compiler` và bảng SQL kỳ vọng | Ngày 2 thống nhất trần với C/D. Ngày 5 giao mẫu SQL, bind và trường hợp từ chối. Ngày 10 giao đối chiếu băm từng mẫu và giải thích phần thay đổi |
| [C](streams/c-postgres.md#bàn-giao-g81) | `posql-postgres`, ví dụ đối chứng, `g6_pg.py`, `g7_pg.py` | Ngày 5 giao ca thử C81.1–2 trên nền cũ và phân tích PG cho ba cặp. Ngày 10 giao SQL trực tiếp, kết quả sau ghép và yêu cầu tách worker, probe, TLS cho D |
| [D](streams/d-integration.md#bàn-giao-g81) | `posql-core`, phụ thuộc chung, công cụ Python còn lại, client .NET, CI, image, mẫu cấu hình, tài liệu chung | Giao hằng trước B/C. Tiếp nhận chẩn đoán từ A–C. D giữ quyền ghi duy nhất trên bộ chạy và thư mục đo. D xác nhận lại sau mỗi lần ghép |

**Thứ tự ghép.** D ghép commit nền với hằng và giao diện chung. Ghép A81.1 cùng C81.4 và bộ thu của D. Ghép B81.3 cùng C81.2 và các ca tràn. Ghép riêng A81.2, A81.3 và A81.4 với các kiểm tra tương ứng. D kiểm lại sau từng bước, lưu ánh xạ SHA trước và sau. Việc ngoài phạm vi tệp của mình chuyển cho đầu mối đang giữ tệp. Khi cần sửa hợp đồng, ghi tác động và chốt lại phiên bản trước khi tiếp tục.

**Cách chuyển việc.** Mỗi luồng cập nhật mục G8.1 của mình khi bắt đầu, khi có thay đổi chặn luồng khác và sau mỗi lần ghép. D cập nhật [bảng chung](status.md) cuối ngày và tại ba mốc bàn giao. Ghi một bản cho mỗi mã việc, kể cả khi chưa chạy được.

```text
Mã việc / mã nghiệm thu / người giữ / trạng thái / giờ UTC
SHA nền / SHA tiêu chí / SHA phần việc / SHA sau ghép
Đầu vào và phiên bản / lệnh tái hiện / kỳ vọng / kết quả thực
Bằng chứng đã lọc / ca còn thiếu / lý do chặn / người nhận và việc kế tiếp
```

**Khi đo dài.** D tạo thư mục riêng bên ngoài checkout sạch. Sau khi chấm, chỉ đưa bằng chứng đã lọc vào `docs/evidence/g8.1/<sha>/<run-id>/`. Ghi `manifest.json`, `functional/`, `plans/`, `diagnosis/`, `legacy/`, `calibration/`, `compat/`, `sales/`, `perf/`, `back/` và [hồ sơ quyết định](g8.1/acceptance.md). Trong `diagnosis/` tách hẳn các lần chạy theo SHA và lần đo. Không dùng chúng để cộng điểm.

Mỗi đường hoàn tất thêm một dòng `trials.jsonl` ở nhóm tương ứng. Cập nhật nguyên tử `progress.json` chung mỗi 30 giây, sau từng đường và khi dừng. Hiện tên nhóm, số hoàn thành trên 207, số đường trong nhóm, pha, cỡ trang, số phiên, thời gian UTC, thời gian đã chạy, dự kiến còn lại và lý do dừng. Nếu không có cập nhật trong 90 giây, kiểm tra trạng thái tiến trình và máy trước khi kết luận. D báo khi đổi nhóm hoặc bị chặn. A/B/C dùng bản sao để đối chiếu, không chạy build hoặc thử tải khác trên máy đo.

## CHG-007

**Áp dụng cho ứng viên v0.7.1.** D giao `MAX_ROWS` và hàm gửi sự kiện tại `c5bc82a`. A dùng OpenSSL và tokio-openssl cho TDS TLS 1.2, bốn bộ mã ECDHE với AES-GCM. B giữ kiểu bind và C kiểm tra kế hoạch, số hàng quét và giao dịch độc lập. [ADR 0005](decisions/0005-g8.1.md) và [bảng thay đổi hợp đồng](contracts.md) quy định đúng ba thay đổi kỳ vọng G8. B/C/D xác nhận giới hạn Customers của ORD-08. A/D xác nhận chỗ cuối của ADM-08 và cửa sổ lỗi của PEER-08. A/C/D chốt giao diện log, TLS, kiểm NOCOUNT và cách lấy số liệu. Riêng BACK-08, giữ phép đo khôi phục bằng SqlClient và xác minh trực tiếp cờ trên một phiên khôi phục TDS độc lập cùng binary G7. D khóa danh sách 19 mã, 207 đường và băm phiên bản công cụ. Các ngưỡng G8 giữ nguyên.

Chỉ đề xuất thay G7 trong lab khi có đủ 19 mã trên một ứng viên sạch. Cần ghi cả lần trượt, dừng dở và SHA từng phần. Đổi SHA ứng viên hoặc tiêu chí sau khi chấm đòi hỏi nghiệm thu lại. Staging và [Q-01, Q-03, Q-04](g4/inputs.md) tiếp tục mở.

## Điều phối G8

**25-12-2026 · [Bàn giao A–D](status.md#bàn-giao-g8).** [12/13 mã](g8/results.md) đạt trên `b5d0933`. Tạm giữ G7. Không thay thế lượt PERF-08 đã chấm bằng kết quả chẩn đoán.

[G8](g8.md) bắt đầu từ [main tại 11a4113](https://github.com/OrgGem/posql/commit/11a41134e0aed00b19d4de41fc2f0f4116603788). Mỗi luồng nhận việc tại tệp của mình, ghi SHA nền, người giữ, mã ca, điều kiện còn thiếu và đầu ra theo mẫu bên dưới. D cập nhật [trạng thái](status.md) sau mỗi lần ghép. Giữ nguyên lịch sử G7. Bộ thử MSSQL Rust cục bộ tiếp tục nằm ngoài Git và CI.

| Chủ trì | Tệp giữ trong G8 | Giao cho ai, khi nào |
|---|---|---|
| [A](streams/a-tds.md) | `posql-tds` và phần kết nối của `posql-server` gồm main, config, admission, health và metrics | Tuần 1 giao D cấu hình, số liệu và bảng trạng thái. Tuần 2–3 giao C thời điểm mở/đóng PG, D các ca hợp lệ, hết hạn và dừng |
| [B](streams/b-compiler.md) | `posql-compiler` và test kỳ vọng SQL | Tuần 1 giao C/D mẫu G7 và SQL G8. Tuần 2 ghép cùng đối chứng C. Tuần 3 xác nhận bộ phủ định và kết quả SqlClient với D |
| [C](streams/c-postgres.md) | `posql-postgres`, `sales_load.rs`, `tests/g6_pg.py`, `tests/g7_pg.py` | Tuần 1 giao D công thức M và dấu kiểm. Tuần 2–3 giao B/D kế hoạch, quyền và cặp SQL trực tiếp. Cùng A xác nhận phiên thực ở PG |
| [D](streams/d-integration.md) | Hợp đồng, tài liệu vận hành, client .NET, `g4.py`, `g7_stall.py`, bộ chạy/chấm G8, image và CI | Khóa phiên bản và ngưỡng trước khi đo. Tích hợp hai phần độc lập, báo kết quả sau mỗi lần ghép. Tuần 4 độc quyền lịch đo dài và chốt quyết định |

**Khi giao lại.** Ghi mã việc và mã trong [ma trận G8](g8/acceptance.md), SHA, phiên bản cấu hình, lệnh chạy, đầu vào, kết quả mong đợi/thực tế, tệp bằng chứng đã lọc và người xử lý tiếp. Ghi cả lỗi và ca chưa chạy. Trong lịch đo, dùng [tiến độ từng đường](g8/benchmark.md) để xác định pha đang chạy. Không build, thay tệp kiểm thử hay chạy tải khác trên máy đo. Cho phép rà soát tài liệu trên bản sao độc lập.

## Điều phối G7

Lịch và người nhận ở [G7](g7.md) và [bảng điều phối](status.md). Mỗi luồng ghi mã việc A7.1–D7.4, người giữ, SHA nền, mã ca, trạng thái, tệp bắt đầu và việc chờ vào phần G7 của chính mình. Khi bàn giao, thêm lệnh tái hiện, đầu vào, kỳ vọng, thực tế, liên kết log đã lọc và người nhận. D chỉ cập nhật kết quả chung sau khi kiểm lại bằng chứng.

| Điểm giao | Người ghi | Bên nhận và điều kiện |
|---|---|---|
| Hồ sơ, kiểu chung, mã lỗi | D giữ core và config | A/B/C cùng duyệt [hợp đồng](contracts.md) cuối tuần 1. Chưa đồng ý thì giữ mô hình giả lập và ghi việc bị chặn |
| Lệnh và kế hoạch dữ liệu | B giữ compiler | A kiểm cờ và token. C so SQL, mapping, kiểu bind. D đối chiếu mẫu độc lập |
| Phiên, số liệu, hủy | A giữ TDS, main.rs và stream.rs | D giữ metrics.rs và cung cấp API đếm. C giao điểm đồng bộ PG. D kiểm TLS và SqlClient |
| Dữ liệu, hiệu năng | C giữ posql-postgres, SQL tham chiếu và công cụ PG trực tiếp | D giữ client .NET, runner, CI, bảng chấm và lịch đo. C không đổi bộ dữ liệu khi D đo |

Giữ trạng thái theo thứ tự đề xuất → đang làm → chờ ghép → đã kiểm trên SHA → đạt hoặc chưa đạt. Khi bị chặn, ghi rõ mã ca, chủ trì và đầu vào còn thiếu. Mỗi lần đổi hợp đồng phải cập nhật cùng lúc mẫu, ma trận và bên tiêu thụ. Định nghĩa số liệu nằm ở [thiết kế phép đo](g7/benchmark.md). Không chuyển tệp thử MSSQL Rust local vào Git hoặc hồ sơ phát hành.

## Điều phối G6

D giữ [lịch bốn tuần](g6.md), [mẫu chuẩn](g6/workload.md) và [ma trận G6](g6/acceptance.md). B sở hữu ngữ nghĩa câu lệnh, C đối chiếu với PG thật và A kiểm tra byte trên đường truyền. D xây kết quả mong đợi độc lập tại client. Tra cứu tiến độ ở [bảng điều phối](status.md).

- Đầu tuần 1, cả bốn luồng đối chiếu hai mẫu truy vấn, trường hợp từ chối và cách lưu mốc. D ghi phiên bản đã thống nhất trước khi ghép.
- Sau mỗi lần ghép, cập nhật mã việc, mã ca, SHA, lệnh, kết quả và việc đang chặn trong tệp luồng. Khi nhận lại từ người khác, bắt đầu từ ca chưa đạt và log tương ứng.
- D sắp lịch riêng cho các phép đo trên cùng máy. Ghi rõ lịch sử G5, kiểm tra nhanh và bằng chứng dài G6. Không thay log đã chốt hoặc chạy phép đo khác đồng thời. Mọi kết luận giới hạn trong lab.

## Điều phối G5

D giữ [lịch G5](g5.md), [quy ước đo](g5/benchmark.md) và [tiêu chí đạt](g5/acceptance.md). G4 tại `753cbb1` là mốc so sánh, [kế hoạch trên main](https://github.com/OrgGem/posql/commit/af49a02eeac48136142840b63aea912c981af86d) chốt ngưỡng và [báo cáo](g5/results.md) chốt kết quả lab. Mọi thử nghiệm G5 dùng dữ liệu tổng hợp và ghi riêng theo SHA. Giữ nguyên bằng chứng G3/G4.

- **Đầu tuần 1.** B chốt mẫu chung với D. A và C thống nhất điểm đo quanh kênh tám hàng. D chốt schema kết quả, đồng hồ, phiên bản công cụ và nơi ghi log. C và D thống nhất một người sửa `pg_load.rs` trong mỗi lượt ghép.
- **Trước mỗi thay đổi.** Luồng phụ trách ghi giả thuyết, phần được phép thay đổi, phép đo đối chứng, tiêu chí loại và cách quay về G4 trong tệp luồng. D xếp lịch riêng cho các phép đo trên cùng máy.
- **Cuối mỗi tuần.** Đối chiếu từng mã việc với dữ liệu, cập nhật [bảng điều phối](status.md) và bàn giao cho tuần tiếp. Khi có lỗi quyền, sai dữ liệu, mất TLS hoặc hủy không an toàn, dừng biến thể và ghi ngay mã ca cho bên nhận.
- **Khi chốt.** D ghi quyết định giữ hoặc loại theo từng SHA. A xác nhận token và hủy, B xác nhận kết quả, C xác nhận quyền và phiên PG. G5 không đóng Q-01, Q-03, Q-04 và không cấp lưu lượng staging.

## Điều phối G4

D cập nhật [phiếu đầu vào](g4/inputs.md) cùng chủ ứng dụng, B, C và vận hành. [Lịch G4](g4.md) phân công 12 đầu việc. Duy trì mã ca G3 trong [bằng chứng gốc](acceptance.md). Kết quả mới ghi theo [ma trận G4](g4/acceptance.md) và thư mục riêng cho mỗi revision. Không thay log G3 khi thử bản mới.

## Khi bắt đầu một phiên làm việc

1. Đọc [bảng điều phối](status.md), mốc trong [kế hoạch](plan.md) và lần bàn giao mới nhất của luồng mình. Kiểm tra Git để nhận biết thay đổi chưa được tích hợp.
2. Chọn một mã việc có đủ đầu vào. Ghi người hoặc phiên giữ việc, trạng thái và mã ca liên quan vào tệp của luồng. Nếu đã có người làm, nhận việc khác hoặc thỏa thuận trước khi sửa cùng tệp.
3. Kiểm tra [phiên bản hợp đồng](contracts.md) và [kỳ vọng theo mã ca](acceptance.md). Nếu thiếu đầu vào, dùng mẫu chuẩn để làm độc lập, ghi rõ phần giả lập.

## Mỗi loại thông tin có một nơi cập nhật

| Câu hỏi | Nơi cập nhật chính | Người duy trì |
|---|---|---|
| Mốc nào đã qua, việc gì cần quyết định? | [status.md](status.md) | D, theo bằng chứng từ các luồng |
| Ai đang làm gì, lần sau tiếp tục ở đâu? | [A](streams/a-tds.md), [B](streams/b-compiler.md), [C](streams/c-postgres.md), [D](streams/d-integration.md) | Từng luồng |
| Thay đổi trường dữ liệu, kiểu và hành vi lỗi? | [contracts.md](contracts.md) và fixture chung khi có | Bên tạo soạn, bên nhận duyệt, D tích hợp |
| Vì sao chọn phương án này? | [ADR](decisions/0001-gateway.md) trong decisions/ | Người đề xuất và người ra quyết định |
| Tính năng nào đã được chứng minh? | [G1–G3](acceptance.md), [G4](g4/results.md), [G5](g5/results.md), [G6](g6/results.md), [G7](g7/results.md) và bằng chứng theo revision | D xác nhận, người chạy cung cấp log đã lọc |

## Quy tắc bàn giao

- Khi nhận việc, đổi trạng thái, gặp vướng mắc hoặc kết thúc phiên, cập nhật đúng tệp luồng. Ghi việc chặn bên khác ngay, nêu đầu mối và mốc cần trả lời. D phản ánh các vấn đề ảnh hưởng nhiều luồng lên bảng chung.
- Dùng các trạng thái **Sẵn sàng → Đang làm → Chờ tích hợp → Đã nghiệm thu**. Khi bị chặn, ghi **Bị chặn** kèm phụ thuộc và điều kiện mở lại. Hoàn thành code cục bộ chỉ đủ để chuyển sang chờ tích hợp.
- Trước khi ghép thay đổi, kiểm tra lại phiên bản các tệp chung. A/B/C sở hữu từng crate theo [cây thư mục](architecture.md). D điều phối thay đổi ở `posql-core`, `Cargo.toml`, `Cargo.lock`, client kiểm thử và CI. Khi sửa `posql-server`, A giữ phần phiên và xác thực, D giữ phần ghép module, hai bên thống nhất tệp cần sửa trước khi bắt đầu.
- D chạy ghép sau mỗi thay đổi hợp đồng và cuối mỗi ngày có tích hợp. Cuối tuần đối chiếu với mốc gần nhất, cập nhật dự báo theo việc còn thiếu. Mỗi lần chuyển mốc phải có revision, lệnh tái hiện, kết quả, giới hạn và người xác nhận.
- Liên kết từ mã việc đến mã ca, commit hoặc PR và log. Dùng dữ liệu tổng hợp. Không lưu mật khẩu, connection string thật, nội dung LOGIN7 hoặc dữ liệu doanh nghiệp vào tài liệu, issue hay log.

## Mẫu ghi ở đầu mục bàn giao của từng luồng

```text
Ngày / người / revision / việc / trạng thái
Đã làm và phần còn thiếu
Hợp đồng đang dùng và thay đổi đề nghị
Bằng chứng theo mã ca, lệnh tái hiện, thật hay giả lập, kết quả, link
Bên cần hành động, quyết định và hạn
Việc tiếp theo, tệp bắt đầu và điều kiện hoàn thành
```

Ví dụ khi B phát hiện kiểu Name khác dự kiến, ghi `B2 · RPC-01 · bị chặn`, chỉ rõ C phải xác nhận kiểu vật lý và A phải xác nhận chiều dài TDS trước G2. D giữ ca chưa đạt đến khi driver đọc đúng schema. Thông báo chat chỉ là lời nhắc, kết luận phải quay về tài liệu.

## Khi hợp đồng thay đổi

1. Mở đề nghị gắn mã như `CHG-001` trong tệp luồng. Ghi ví dụ trước/sau, lý do, mã ca bị ảnh hưởng, các bên tiêu thụ, tương thích ngược và cách hoàn tác.
2. Bên tạo cùng mọi bên nhận rà soát. D cấp phiên bản mới khi thay đổi ngữ nghĩa, cập nhật [hợp đồng](contracts.md) và mẫu chuẩn. Nếu thay đổi ranh giới kiến trúc hay phạm vi, thêm ADR có ngày, trạng thái, lựa chọn, quyết định và hệ quả.
3. Ghép theo thứ tự hợp đồng và fixture → bên tạo và bên dùng → kiểm thử xuyên suốt. Dùng một thay đổi đồng bộ hoặc giữ song song hai phiên bản trong lúc chuyển. Không ghép một phiên bản làm hỏng luồng còn lại.
4. Nếu sai kết quả hoặc sai kiểu, thu hồi quy tắc mới, quay về hợp đồng đã kiểm chứng và ghi ca hồi quy trước khi mở lại. D ghi kết quả trên bảng mốc.

## CHG-006 · Khóa chính và chỗ trước đăng nhập

**Đã ghép tại `b5d0933` theo tiêu chí ngày 24-12-2026.** Xem [ADR 0004](decisions/0004-g8.md) và [v0.7](contracts.md). A/D duyệt điều kiện chuyển P → S và cách lấy số liệu. B/C xác nhận ba thay đổi SQL và các trường hợp giữ vị trí NULL. C/D kiểm bốn dấu kiểm trang, SQL đối chứng và tính toàn vẹn của từng cặp. D ghi SHA tiêu chí, chốt phiên bản công cụ và lịch theo [G8](g8.md).

D ghép thay đổi SQL cùng đối chứng và bài hủy. Ghép riêng tiếp nhận cùng kiểm tra sức chứa, readiness và số liệu. Chỉ chạy nghiệm thu chung sau khi cả hai phần đạt kiểm tra độc lập. Nếu một phần chưa đạt, giữ G7, bàn giao lỗi cho luồng liên quan và chạy lại trên ứng viên mới. Việc thay đổi giới hạn và số liệu đòi hỏi khôi phục cả cấu hình, cách giám sát và binary theo [BACK-08](g8/acceptance.md).

## CHG-005 · Lệnh phiên và ánh xạ hai bảng

**Tối ưu tại `f31d5a7` giữ hợp đồng v0.6.** A và C dùng chung giới hạn tám hàng. B giữ nguyên thứ tự bind và tập lệnh. C kiểm hết điều kiện trước SELECT, dọn giao dịch trước khi tái sử dụng phiên. D giữ [hồ sơ gốc](g7/results-519a6cc.md), [chạy lại theo SHA](g7/results.md) và bàn giao [bốn luồng](status.md). Không đổi lịch, ngưỡng hoặc dữ liệu chấm.

**Đã ghép 24-12-2026 trên `519a6cc`.** Trước thay đổi, compiler trả một QueryPlan và dùng cờ `reads_customers`. G6 từ chối J1. Sau thay đổi, hồ sơ sales-v2 cho phép J1 với hai nguồn đã biết và xử lý S1 tại phiên. Hồ sơ mặc định giữ nguyên hành vi trước đây. Xem [ADR 0003](decisions/0003-sales.md) và [câu lệnh cụ thể](g7/workload.md).

A duyệt SES-07 và TYPE-07, B duyệt JOIN-07 và REJ-07, C duyệt MAP-07 và LIVE-07, D giữ COMPAT-07, OPS-07, REG-07, LOAD-07 và BACK-07. A/C cùng duyệt CAN-07. D ghi [hợp đồng v0.6](contracts.md) sau khi ghép năm crate với các kiểm thử tương ứng. Xem [kết quả theo mã](g7/results.md). Nếu sai, dừng phát mẫu mới, khôi phục client và bản G6 theo [BACK-07](g7/acceptance.md).

## CHG-004 · TOP tham số đã ghép cho G6

**Đã ghép ngày 23-12-2026 tại `22b6e86`.** B6.1 triển khai theo [ADR 0002](decisions/0002-pagination.md). G5 từ chối `TOP (@take)` bằng 50001. Với [RPC hợp lệ](g6/workload.md), G6 nhận giá trị int từ 0 đến 1.000, sinh `LIMIT $1::integer` và đánh số tham số còn lại theo lần dùng đầu. Trang sau dùng `@last` ở vị trí 2. Không đổi cú pháp TOP hằng, cấu trúc QueryPlan, kiểu trên TDS hay `customers-v1`.

A duyệt TDS-06 và lỗi phiên, B duyệt PLAN-06 và REJ-06, C duyệt LIVE-06 và D duyệt PAGE-06. A/C xác nhận CAN-06, D giữ hai bài đo và đường quay lui. D đã cập nhật [hợp đồng v0.5](contracts.md) và mẫu cùng thay đổi triển khai. V0.4 vẫn dùng cho G5. Khi quay lui, client ngừng phát TOP tham số trước khi mở phiên mới trên G5 theo [BACK-06](g6/acceptance.md).

## CHG-003 · Đo thời gian trong lab

A và D đã ghép bộ đếm theo từng phản hồi, tắt mặc định. [Quy ước v0.4](contracts.md) giữ nguyên kiểu dữ liệu chung. C báo thời gian PG và cờ tái sử dụng statement. B xác nhận SQL và metadata. D chỉ phân tích đồng hồ PG theo thứ tự trên **một phiên duy nhất**. Khi có nhiều phiên, dùng số liệu có thể đối chiếu tại client. Đề xuất tiếp theo về bind được ghi ở CHG-004.

## CHG-002 · G4 tích hợp trên Customers

Hợp đồng v0.4 được ghép trong commit `aeb5921` và kiểm thử lại trên `2da85b7` sau khi giới hạn LOGIN7, tách cấu hình lab và loại bảng con kế thừa. A kết thúc phiên khi đường ghi bị chặn, C chịu trách nhiệm TLS cho cả hai kết nối, B bổ sung vị từ cho phép và D xác nhận qua SqlClient. Bộ thử `f9c76b8` bổ sung trường hợp ghi TLS chờ đồng thời với khóa PG. Xem [kết quả G4](g4/results.md). Phần chẩn đoán tiếp theo đã được ghi trong CHG-003. Giữ nguyên Q-01, Q-03, Q-04 tới khi có xác nhận thật.

## CHG-001 · G3 đã tích hợp trong lab

Ngày 21-12-2026, D ghép hợp đồng v0.3. B đưa phiên bản ánh xạ vào plan, C nhận plan và phát từng hàng, A/D đọc kênh, xử lý hủy và kết thúc TDS. Giới hạn 32 cột đặt tại `posql-core`. Các crate cần được build cùng revision. Hình dạng SQLBatch và RPC trên đường truyền giữ nguyên. Client phải kiểm tra lỗi khi đọc tới cuối và mở lại kết nối sau hủy hoặc 50002.

D lưu bằng chứng theo [mã ca](acceptance.md). Khi bàn giao, chuyển cùng lúc mã nguồn, lockfile, log và JSON đo tải. Mỗi người nhận đọc mục mới nhất của luồng, kiểm tra phiên bản mapping và tái hiện ca mình phụ trách. Thay đổi tiếp theo đã được ghi tại CHG-002. Với lỗi tích hợp, D dừng cấp phiên thử, khôi phục cấu hình đã kiểm chứng và chạy lại SEL-02 trước khi mở lại.

## Mẫu mô tả khi đề nghị tích hợp

- Mã việc, mốc, người phụ trách và các tệp thay đổi.
- Hợp đồng trước/sau, luồng phải duyệt và ảnh hưởng đến cấu hình.
- Mã ca, lệnh chạy, revision, môi trường, số đạt/lỗi/bỏ qua/chưa chạy và lý do.
- Rủi ro còn lại, cách quay lui, liên kết bàn giao và việc người tiếp theo cần làm.

Bản G4 đã được push. Xem [GitHub Actions cho G4](https://github.com/OrgGem/posql/actions/runs/51260398405). Xem [quy trình CI](../deploy/README.md).
