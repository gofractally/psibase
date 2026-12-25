#include <psibase/nativeTables.hpp>

#include <algorithm>

namespace psibase
{
   auto statusKey() -> KeyPrefixType
   {
      return std::tuple{statusTable, nativeTablePrimaryIndex};
   }
   auto StatusRow::key() -> KeyPrefixType
   {
      return statusKey();
   }

   auto ConfigRow::key() -> KeyPrefixType
   {
      return std::tuple{configTable, nativeTablePrimaryIndex};
   }

   auto WasmConfigRow::key(NativeTableNum TableNum) -> KeyPrefixType
   {
      return std::tuple{TableNum, nativeTablePrimaryIndex};
   }

   auto codePrefix() -> KeyPrefixType
   {
      return std::tuple{codeTable, nativeTablePrimaryIndex};
   }

   auto codeKey(AccountNumber codeNum) -> CodeKeyType
   {
      return std::tuple{codeTable, nativeTablePrimaryIndex, codeNum};
   }

   auto CodeRow::key() const -> CodeKeyType
   {
      return codeKey(codeNum);
   }

   auto codeByHashKey(const Checksum256& codeHash, uint8_t vmType, uint8_t vmVersion)
       -> CodeByHashKeyType
   {
      return std::tuple{codeByHashTable, nativeTablePrimaryIndex, codeHash, vmType, vmVersion};
   }

   auto CodeByHashRow::key() const -> CodeByHashKeyType
   {
      return codeByHashKey(codeHash, vmType, vmVersion);
   }

   auto getCodeKeys(const std::vector<BlockHeaderAuthAccount>& services)
       -> std::vector<CodeByHashKeyType>
   {
      std::vector<decltype(codeByHashKey(Checksum256(), 0, 0))> result;
      for (const auto& s : services)
      {
         result.push_back(codeByHashKey(s.codeHash, s.vmType, s.vmVersion));
      }
      std::sort(result.begin(), result.end());
      result.erase(std::unique(result.begin(), result.end()), result.end());
      return result;
   }

   auto notifyKey(NotifyType type) -> NotifyKeyType
   {
      return std::tuple{notifyTable, nativeTablePrimaryIndex, type};
   }
   auto NotifyRow::key() const -> NotifyKeyType
   {
      return notifyKey(type);
   }

   auto blockDataPrefix() -> KeyPrefixType
   {
      return std::tuple{blockDataTable, nativeTablePrimaryIndex};
   }
   auto blockDataKey(const Checksum256& id) -> BlockDataKeyType
   {
      return std::tuple{blockDataTable, nativeTablePrimaryIndex, id};
   }
   auto BlockDataRow::key() const -> BlockDataKeyType
   {
      return blockDataKey(blockId);
   }

   auto consensusChangePrefix() -> KeyPrefixType
   {
      return std::tuple{consensusChangeTable, nativeTablePrimaryIndex};
   }
   auto consensusChangeKey(BlockNum num) -> ConsensusChangeKeyType
   {
      return std::tuple{consensusChangeTable, nativeTablePrimaryIndex, num};
   }
   auto ConsensusChangeRow::key() const -> ConsensusChangeKeyType
   {
      return consensusChangeKey(start);
   }

   auto snapshotPrefix() -> KeyPrefixType
   {
      return std::tuple{snapshotTable, nativeTablePrimaryIndex};
   }
   auto snapshotKey(const Checksum256& id) -> SnapshotKeyType
   {
      return std::tuple{snapshotTable, nativeTablePrimaryIndex, id};
   }
   auto SnapshotRow::key() const -> SnapshotKeyType
   {
      return snapshotKey(id);
   }

   auto scheduledSnapshotKey(BlockNum num) -> ScheduledSnapshotKeyType
   {
      return std::tuple{scheduledSnapshotTable, nativeTablePrimaryIndex, num};
   }
   auto ScheduledSnapshotRow::key() const -> ScheduledSnapshotKeyType
   {
      return scheduledSnapshotKey(blockNum);
   }

   auto logTruncateKey() -> LogTruncateKeyType
   {
      return std::tuple{logTruncateTable, nativeTablePrimaryIndex};
   }
   auto LogTruncateRow::key() const -> LogTruncateKeyType
   {
      return logTruncateKey();
   }

   auto socketPrefix() -> KeyPrefixType
   {
      return std::tuple{socketTable, nativeTablePrimaryIndex};
   }
   auto socketKey(std::int32_t fd) -> SocketKeyType
   {
      return std::tuple{socketTable, nativeTablePrimaryIndex, fd};
   }
   auto SocketRow::key() const -> SocketKeyType
   {
      return socketKey(fd);
   }

   auto runPrefix() -> KeyPrefixType
   {
      return std::tuple{runTable, nativeTablePrimaryIndex};
   }
   auto runKey(std::uint64_t id) -> RunKeyType
   {
      return std::tuple{runTable, nativeTablePrimaryIndex, id};
   }
   auto RunRow::key() const -> RunKeyType
   {
      return runKey(id);
   }

   auto envPrefix() -> KeyPrefixType
   {
      return std::tuple{envTable, nativeTablePrimaryIndex};
   }
   auto envKey(std::string_view name) -> EnvKeyType
   {
      return std::tuple{envTable, nativeTablePrimaryIndex, std::string(name)};
   }
   auto EnvRow::key() const -> EnvKeyType
   {
      return envKey(name);
   }

   auto hostConfigKey() -> HostConfigKeyType
   {
      return std::tuple{hostConfigTable, nativeTablePrimaryIndex};
   }
   auto HostConfigRow::key() const -> HostConfigKeyType
   {
      return hostConfigKey();
   }

   auto pendingShutdownKey() -> KeyPrefixType
   {
      return std::tuple{pendingShutdownTable, nativeTablePrimaryIndex};
   }
   auto PendingShutdownRow::key() const -> KeyPrefixType
   {
      return pendingShutdownKey();
   }

   auto timerKey() -> KeyPrefixType
   {
      return std::tuple{timerTable, nativeTablePrimaryIndex};
   }
   auto TimerRow::key() const -> KeyPrefixType
   {
      return timerKey();
   }

   auto usagePrefix() -> KeyPrefixType
   {
      return std::tuple{usageTable, nativeTablePrimaryIndex};
   }
   auto usageKindPrefix(UsageKind kind) -> std::tuple<std::uint16_t, std::uint8_t, std::uint8_t>
   {
      return std::tuple{usageTable, nativeTablePrimaryIndex, static_cast<std::uint8_t>(kind)};
   }
   auto usageKey(const UsageIdentity& identity) -> UsageKeyType
   {
      return std::tuple{usageTable, nativeTablePrimaryIndex,
                        static_cast<std::uint8_t>(identity.kind), identity.id};
   }
   auto UsageRow::key() const -> UsageKeyType
   {
      return usageKey(identity());
   }

   auto usageConfigKey() -> KeyPrefixType
   {
      return std::tuple{usageConfigTable, nativeTablePrimaryIndex};
   }
   auto UsageConfigRow::key() const -> KeyPrefixType
   {
      return usageConfigKey();
   }

   auto socketIdentityKey(std::int32_t fd) -> SocketIdentityKeyType
   {
      return std::tuple{socketIdentityTable, nativeTablePrimaryIndex, fd};
   }
   auto SocketIdentityRow::key() const -> SocketIdentityKeyType
   {
      return socketIdentityKey(fd);
   }

   auto runOriginKey(std::uint64_t run) -> RunOriginKeyType
   {
      return std::tuple{runOriginTable, nativeTablePrimaryIndex, run};
   }
   auto RunOriginRow::key() const -> RunOriginKeyType
   {
      return runOriginKey(run);
   }

   auto markedOutletKey() -> KeyPrefixType
   {
      return std::tuple{markedOutletTable, nativeTablePrimaryIndex};
   }
   auto MarkedOutletRow::key() const -> KeyPrefixType
   {
      return markedOutletKey();
   }

   auto adminSocketKey(std::int32_t fd) -> AdminSocketKeyType
   {
      return std::tuple{adminSocketTable, nativeTablePrimaryIndex, fd};
   }
   auto AdminSocketRow::key() const -> AdminSocketKeyType
   {
      return adminSocketKey(fd);
   }

   auto deltaCommitKey(BlockNum through, AccountNumber producer) -> DeltaCommitKeyType
   {
      return std::tuple{deltaCommitTable, nativeTablePrimaryIndex, through, producer};
   }
   auto deltaCommitPrefix() -> KeyPrefixType
   {
      return std::tuple{deltaCommitTable, nativeTablePrimaryIndex};
   }
   auto DeltaCommitRow::key() const -> DeltaCommitKeyType
   {
      return deltaCommitKey(through, producer);
   }

   auto deltaAttestKey() -> KeyPrefixType
   {
      return std::tuple{deltaAttestTable, nativeTablePrimaryIndex};
   }
   auto DeltaAttestRow::key() -> KeyPrefixType
   {
      return deltaAttestKey();
   }

   auto recentBlockKey(std::uint8_t slot) -> RecentBlockKeyType
   {
      return std::tuple{recentBlockTable, nativeTablePrimaryIndex, slot};
   }
   auto RecentBlockRow::key() const -> RecentBlockKeyType
   {
      return recentBlockKey(slot);
   }
}  // namespace psibase
