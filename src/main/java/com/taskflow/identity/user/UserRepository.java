package com.taskflow.identity.user;

import jakarta.persistence.LockModeType;
import java.time.Instant;
import java.util.List;
import java.util.Optional;
import org.springframework.data.domain.Limit;
import org.springframework.data.jpa.repository.JpaRepository;
import org.springframework.data.jpa.repository.Lock;
import org.springframework.data.jpa.repository.Query;
import org.springframework.data.repository.query.Param;

public interface UserRepository extends JpaRepository<User, Long> {
    Optional<User> findByEmail(String email);

    boolean existsByEmail(String email);

    // 추후 확장: provider별 조회
    Optional<User> findByEmailAndProvider(String email, Provider provider);

    @Query("select u.provider from User u where u.id = :id")
    Optional<Provider> findProviderById(@Param("id") Long id);

    @Lock(LockModeType.PESSIMISTIC_WRITE)
    @Query("select u from User u where u.id = :id")
    Optional<User> findByIdForUpdate(@Param("id") Long id);

    long countByProviderAndExpiresAtAfter(Provider provider, Instant expiresAt);

    List<User> findByProviderAndExpiresAtLessThanEqualOrderByExpiresAtAsc(
            Provider provider, Instant expiresAt, Limit limit);
}
