import type { MediaResolveRequest, MediaResourceSnapshot, ResourceRequest, Released, SeparationEnsureRequest, SeparationTaskSnapshot, SeparationTaskRequest, SeparationReleaseRequest, ArtifactRequest, LeaseRequest, TrackSnapshot, SeparationCommand, SeparationConfiguration, SchedulerPolicy, SchedulerStatus, AutomaticSeparationRule, AutomaticSeparationRules, EventRequest, EventBatch, SeparationListRequest, SeparationTaskList } from './generated/miaobb/v2/playback'

// Method routing is handwritten; payloads remain generated from playback.proto.
export interface PlaybackMethods {
  'system.handshake': { request: Record<string, never>; response: { selectedProtocolVersion: number; capabilities: string[]; platform: string } }
  'media.resolve': { request: MediaResolveRequest; response: MediaResourceSnapshot }
  'media.get': { request: ResourceRequest; response: MediaResourceSnapshot }
  'events.get': { request: EventRequest; response: EventBatch }
  'separation.list': { request: SeparationListRequest; response: SeparationTaskList }
  'scheduler.get': { request: Record<string, never>; response: SchedulerStatus }
  'scheduler.update': { request: SchedulerPolicy; response: SchedulerStatus }
  'scheduler.rules': { request: Record<string, never>; response: AutomaticSeparationRules }
  'scheduler.putRule': { request: AutomaticSeparationRule; response: AutomaticSeparationRule }
  'separation.configuration': { request: Record<string, never>; response: SeparationConfiguration }
  'separation.ensure': { request: SeparationEnsureRequest; response: SeparationTaskSnapshot }
  'separation.pause': { request: SeparationCommand; response: SeparationTaskSnapshot }
  'separation.cancel': { request: SeparationCommand; response: SeparationTaskSnapshot }
  'separation.resume': { request: SeparationCommand; response: SeparationTaskSnapshot }
  'separation.get': { request: SeparationTaskRequest; response: SeparationTaskSnapshot }
  'separation.releaseRequest': { request: SeparationReleaseRequest; response: Released }
  'artifact.acquire': { request: ArtifactRequest; response: TrackSnapshot }
  'artifact.get': { request: LeaseRequest; response: TrackSnapshot }
  'artifact.release': { request: LeaseRequest; response: Released }
  'media.release': { request: ResourceRequest; response: Released }
}
export type PlaybackMethod = keyof PlaybackMethods
export type PlaybackRequest<M extends PlaybackMethod> = PlaybackMethods[M]['request']
export type PlaybackResponse<M extends PlaybackMethod> = PlaybackMethods[M]['response']
