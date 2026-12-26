// TLS client for disposable lab sessions. Always validate the server certificate.
import { readFileSync } from 'node:fs';
import { Connection } from 'tedious';

export const session = new Connection({
  server: '127.0.0.1',
  authentication: {
    type: 'default',
    options: { userName: process.env.POSQL_USER, password: process.env.POSQL_PASSWORD }
  },
  options: {
    port: Number(process.env.POSQL_PORT), database: 'Sales', encrypt: true, serverName: 'localhost',
    trustServerCertificate: false, connectTimeout: 8000, requestTimeout: 8000, cancelTimeout: 1800,
    cryptoCredentialsDetails: { ca: readFileSync(process.env.SSL_CERT_FILE) }
  }
});
