import { adminReportsDataSource } from './reportsApi'
import type { AdminReportsDataSource } from './reports'

export async function getAdminReportsDataSource(): Promise<AdminReportsDataSource> {
  if (import.meta.env.DEV && import.meta.env.VITE_ENABLE_REPORT_FIXTURES === 'true') {
    const { createFixtureReportsDataSource } = await import('./reportsFixtures')
    return createFixtureReportsDataSource()
  }

  return adminReportsDataSource
}
