import { authHeaders, request, requestBlobWithProgress } from './http.js'
import {
  mapApiHistory,
  mapApiListResponse,
  mapApiReportDetail,
  type ReportApiDetailResponse,
  type ReportApiHistoryResponse,
  type ReportApiListResponse,
} from './reportApiMapper.js'
import { reportFiltersToSearchParams } from './reportQuery.js'
import type {
  AdminReportsDataSource,
  ReportDownloadProgress,
  ReportListFilters,
  ReportListQuery,
  ReportNavigationView,
} from './reports.js'

export interface ReportsApiClient {
  readonly supportsListFilters?: boolean
  readonly supportsNavigation?: boolean
  listReports(token: string, query: ReportListQuery, signal?: AbortSignal): Promise<ReportApiListResponse>
  getReport(token: string, reportId: string, signal?: AbortSignal): Promise<ReportApiDetailResponse>
  getHistory(token: string, reportId: string, signal?: AbortSignal): Promise<ReportApiHistoryResponse>
  getReportNavigation?(
    token: string,
    reportId: string,
    query: ReportListFilters,
    signal?: AbortSignal,
  ): Promise<ReportNavigationView>
  downloadFlashback?(
    token: string,
    reportId: string,
    signal?: AbortSignal,
    onProgress?: (progress: ReportDownloadProgress) => void,
  ): Promise<Blob>
}

const httpReportsApiClient: ReportsApiClient = {
  // Contract 2027-01-01/6-a0 is published and the routes are registered.
  supportsListFilters: true,
  supportsNavigation: true,
  listReports(token, query, signal) {
    const params = reportFiltersToSearchParams(query, { page: query.page, perPage: query.perPage })
    return request<ReportApiListResponse>(`/api/admin/reports?${params.toString()}`, {
      headers: authHeaders(token, { 'Content-Type': 'application/json' }),
      signal,
    })
  },
  getReport(token, reportId, signal) {
    return request<ReportApiDetailResponse>(`/api/admin/reports/${encodeURIComponent(reportId)}`, {
      headers: authHeaders(token, { 'Content-Type': 'application/json' }),
      signal,
    })
  },
  getHistory(token, reportId, signal) {
    return request<ReportApiHistoryResponse>(`/api/admin/reports/${encodeURIComponent(reportId)}/history`, {
      headers: authHeaders(token, { 'Content-Type': 'application/json' }),
      signal,
    })
  },
  getReportNavigation(token, reportId, query, signal) {
    const params = reportFiltersToSearchParams(query)
    const suffix = params.size > 0 ? `?${params.toString()}` : ''
    return request<ReportNavigationView>(`/api/admin/reports/${encodeURIComponent(reportId)}/navigation${suffix}`, {
      headers: authHeaders(token, { 'Content-Type': 'application/json' }),
      signal,
    })
  },
  async downloadFlashback(token, reportId, signal, onProgress) {
    const blob = await requestBlobWithProgress(`/api/admin/reports/${encodeURIComponent(reportId)}/archive`, {
      headers: authHeaders(token),
      signal,
      onProgress,
    })
    if (blob.type !== 'application/zip') {
      throw new Error('Сервер вернул ответ без Content-Type application/zip; файл не сохранён.')
    }
    return blob
  },
}

export function createAdminReportsDataSource(client: ReportsApiClient): AdminReportsDataSource {
  const source: AdminReportsDataSource = {
    kind: 'api',
    supportsListFilters: client.supportsListFilters === true,
    supportsNavigation: client.supportsNavigation === true,
    async listReports(token, query, signal) {
      return mapApiListResponse(await client.listReports(token, query, signal))
    },
    async getReport(token, reportId, signal) {
      return mapApiReportDetail(await client.getReport(token, reportId, signal))
    },
    async getHistory(token, reportId, signal) {
      return mapApiHistory(await client.getHistory(token, reportId, signal))
    },
  }

  if (client.getReportNavigation) {
    source.getReportNavigation = (token, reportId, query, signal) => (
      client.getReportNavigation!(token, reportId, query, signal)
    )
  }
  if (client.downloadFlashback) {
    source.downloadFlashback = (token, reportId, signal, onProgress) => client.downloadFlashback!(token, reportId, signal, onProgress)
  }
  return source
}

export const adminReportsDataSource = createAdminReportsDataSource(httpReportsApiClient)
